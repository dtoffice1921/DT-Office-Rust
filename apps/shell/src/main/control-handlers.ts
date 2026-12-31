import { existsSync } from 'node:fs'
import type { WebContents } from 'electron'
import type {
  ControlReply,
  ControlRequest,
  ControlTarget,
  RendererControlReply,
  RendererControlRequest,
  ShowPlacement,
} from '@dtoffice/cli/control-protocol'
import type { TabKind } from '../shared/tabs-api'

export interface ControlHost {
  reveal(): void
  /**
   * Makes the main window if there is none, without raising the app. On macOS the
   * app keeps running, and answering here, after its window is closed; documents
   * only open in a window.
   */
  ensureWindow?(): void
  openDocument(path: string): boolean
  activateTab(id: string): void
  findTab(path: string): { id: string; kind: TabKind; webContents: WebContents } | undefined
  /**
   * Where a file opened from a temporary or cache folder (a Mail or chat
   * attachment, /tmp) is kept: the shell opens a copy there, so its tab has that
   * path, not the one the caller knows. Undefined for every other file.
   */
  openedAs?(path: string): string | undefined
  /**
   * Slides: plays the document of this editor tab in its own show window, placed
   * by `placement` (a show already running for the tab is replaced), and returns
   * that window's webContents; null when no window could be made.
   */
  startShow?(editor: WebContents, slide: number, placement: ShowPlacement): WebContents | null
  /** The show window `startShow` opened for this editor tab, while it is open. */
  showFor?(editor: WebContents): WebContents | undefined
  /** ms to keep asking a renderer that has not loaded its document yet */
  readyTimeoutMs?: number
}

const TARGET_KIND_BY_TAB: Partial<Record<TabKind, ControlTarget['kind']>> = {
  slides: 'slide',
  docs: 'block',
  sheets: 'range',
  pdf: 'page',
}

type FoundTab = ReturnType<ControlHost['findTab']>

/** The tab showing `path`, or the copy the shell opened for it (`openedAs`). */
function tabFor(host: ControlHost, path: string): FoundTab {
  const tab = host.findTab(path)
  if (tab) return tab
  const copy = host.openedAs?.(path)
  return copy && copy !== path ? host.findTab(copy) : undefined
}

/**
 * Runs one CLI control request against the open tabs. Renderers register
 * `window.__genofficeControl`; the shell evaluates it through the debugger
 * channel, so no preload surface grows and an unloaded document simply
 * answers `not_ready` until its file is in.
 */
export function controlHandler(host: ControlHost): (req: ControlRequest) => Promise<ControlReply> {
  return async (req) => {
    if (!existsSync(req.path)) {
      return fail('file_not_found', `file not found: ${req.path}`)
    }
    if (req.cmd === 'present') return present(host, req)
    if (req.cmd === 'show') {
      const tab = tabFor(host, req.path)
      const show = tab && host.showFor?.(tab.webContents)
      if (!show) {
        // nothing playing: asking where it is, or stopping it, is not an error
        if (req.action === 'state' || req.action === 'stop') {
          return { ok: true, result: { active: false } }
        }
        return fail('target_not_found', `no slide show is running for ${req.path}`, {
          suggestion: 'send present first',
        })
      }
      const request: RendererControlRequest = { cmd: 'show', action: req.action }
      if (req.slide !== undefined) request.slide = req.slide
      return ask(show, request, host.readyTimeoutMs)
    }
    if (req.cmd === 'open') {
      host.reveal()
      // the tab lookup resolves links and casing; the raw-path route would open a twin tab
      const existing = tabFor(host, req.path)
      if (existing) host.activateTab(existing.id)
      else if (!host.openDocument(req.path)) {
        return fail('unsupported', `DTOffice cannot open ${req.path}`)
      }
      if (!req.target) return { ok: true, result: { opened: req.path } }
      const tab = existing ?? tabFor(host, req.path)
      if (!tab) return fail('file_not_open_in_gui', `no editor tab is showing ${req.path}`)
      const expected = TARGET_KIND_BY_TAB[tab.kind]
      if (expected !== req.target.kind) {
        return fail('unsupported', `a ${tab.kind} tab takes a --${flagFor(expected)} target`, {
          supported: expected ? [flagFor(expected)] : [],
        })
      }
      return ask(tab.webContents, { cmd: 'goto', target: req.target }, host.readyTimeoutMs)
    }
    const tab = tabFor(host, req.path)
    if (!tab) {
      return fail('file_not_open_in_gui', `DTOffice does not have ${req.path} open`, {
        suggestion: `dtoffice open ${req.path}`,
      })
    }
    return ask(tab.webContents, { cmd: 'selection' }, host.readyTimeoutMs)
  }
}

/**
 * `present`: open the file if it is not open (without bringing DTOffice to the
 * front: the app that asked keeps it), wait until its editor has the document,
 * then play it in a show window and answer with the show's state.
 */
async function present(
  host: ControlHost,
  req: Extract<ControlRequest, { cmd: 'present' }>,
): Promise<ControlReply> {
  if (!host.startShow) return fail('unsupported', 'this DTOffice cannot play slide shows')
  let tab = tabFor(host, req.path)
  if (!tab) {
    host.ensureWindow?.()
    if (!host.openDocument(req.path)) return fail('unsupported', `DTOffice cannot open ${req.path}`)
    tab = tabFor(host, req.path)
  }
  if (!tab) return fail('file_not_open_in_gui', `no editor tab is showing ${req.path}`)
  if (tab.kind !== 'slides') {
    return fail('unsupported', `only presentations play as a slide show, not a ${tab.kind} tab`)
  }
  // the editor answers `selection` once its document is in
  const ready = await ask(tab.webContents, { cmd: 'selection' }, host.readyTimeoutMs)
  if (!ready.ok) return ready
  const show = host.startShow(tab.webContents, req.slide ?? 0, req.placement)
  if (!show) return fail('app_unavailable', 'the slide show window could not be opened')
  return ask(show, { cmd: 'show', action: 'state' }, host.readyTimeoutMs)
}

function flagFor(kind: ControlTarget['kind'] | undefined): string {
  switch (kind) {
    case 'slide':
      return 'slide'
    case 'block':
      return 'block'
    case 'range':
      return 'range'
    case 'page':
      return 'page'
    default:
      return 'target'
  }
}

function fail(
  reason: Extract<ControlReply, { ok: false }>['error']['reason'],
  message: string,
  detail?: Record<string, unknown>,
): ControlReply {
  return { ok: false, error: { reason, message, ...(detail ? { detail } : {}) } }
}

async function ask(
  wc: WebContents,
  request: RendererControlRequest,
  readyTimeoutMs = 20_000,
): Promise<ControlReply> {
  const deadline = Date.now() + readyTimeoutMs
  for (;;) {
    const reply = await evaluateControl(wc, request)
    if (reply.status === 'ok') return { ok: true, result: reply.result }
    if (reply.status === 'error') return { ok: false, error: reply.error }
    if (Date.now() > deadline) {
      return fail('app_unavailable', 'the editor did not finish loading the document in time')
    }
    await new Promise((r) => setTimeout(r, 250))
  }
}

async function evaluateControl(
  wc: WebContents,
  request: RendererControlRequest,
): Promise<RendererControlReply> {
  if (wc.isDestroyed() || wc.isLoading()) return { status: 'not_ready' }
  const script = `(async () => {
    const handler = window.__genofficeControl
    if (typeof handler !== 'function') return { status: 'not_ready' }
    try {
      return await handler(${JSON.stringify(request)})
    } catch (err) {
      return { status: 'error', error: { reason: 'app_unavailable', message: String(err && err.message || err) } }
    }
  })()`
  try {
    const reply = (await wc.executeJavaScript(script, true)) as RendererControlReply | undefined
    return reply && typeof reply === 'object' && 'status' in reply ? reply : { status: 'not_ready' }
  } catch {
    return { status: 'not_ready' }
  }
}
