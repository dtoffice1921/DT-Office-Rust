/**
 * Driven slide show: another app on this computer (DT Show, through the shell's
 * control socket) asks for a presentation to play in a window it places, then
 * steps it. The window loads the slides renderer with ?mode=show, which runs the
 * normal SlideShowView (transitions, animations, media) with no system
 * fullscreen of its own: placement is done here.
 *
 * Like the presenter's audience window, it shares the editor tab's Session (one
 * reference per wc.id), so read-only IPC works and unsaved edits play too. It is
 * a viewer: it never counts as holding the document open.
 *
 * The window is shown inactive, so the app that asked keeps the keyboard and the
 * front: it forwards Next/Previous through the socket.
 */
import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { rendererUrl } from '@dtoffice/electron-utils'
import { BrowserWindow, ipcMain, screen, shell } from 'electron'
import type { WebContents } from 'electron'
import { runtime, sessions, viewerWcIds } from './session-state'

/** Same shape as the control protocol's ShowPlacement (packages/cli/src/control-protocol.ts). */
export interface ShowPlacement {
  mode: 'screen' | 'window'
  x: number
  y: number
  width: number
  height: number
}

/** DT Show's bundle identifier (dt-show/macos/build-app.sh) and where to get it. */
export const DT_SHOW_BUNDLE_ID = 'com.dtoffice.dtshow'
export const DT_SHOW_DOWNLOAD_URL = 'https://github.com/dtoffice1921/dt-show/releases/latest'

/**
 * The other direction: Slide Show › Play in DT Show hands the saved file to DT
 * Show, which adds it to its run sheet and plays it through `present` above.
 */
export function registerDtShowIpc(): void {
  ipcMain.handle('slides:open-in-dt-show', async (e) => {
    const path = sessions.get(e.sender.id)?.path
    if (!path || !existsSync(path)) return 'no_file'
    if (process.platform !== 'darwin') return 'missing'
    const opened = await new Promise<boolean>((resolve) => {
      execFile('/usr/bin/open', ['-b', DT_SHOW_BUNDLE_ID, path], (err) => resolve(!err))
    })
    if (opened) return 'ok'
    void shell.openExternal(DT_SHOW_DOWNLOAD_URL)
    return 'missing'
  })
}

/** Editor wc.id -> its driven show window */
const remoteShows = new Map<number, BrowserWindow>()

/** Editors that already end their show when they close */
const watchedEditors = new WeakSet<WebContents>()

/** The show window started for this editor, while it is open. */
export function remoteShowFor(editor: WebContents): WebContents | undefined {
  const win = remoteShows.get(editor.id)
  return win && !win.isDestroyed() ? win.webContents : undefined
}

export function stopRemoteShow(editor: WebContents): void {
  const win = remoteShows.get(editor.id)
  remoteShows.delete(editor.id)
  if (win && !win.isDestroyed()) win.close()
}

/** Rounded and clamped to at least one point: BrowserWindow wants integers. */
export function placementBounds(p: ShowPlacement): Electron.Rectangle {
  return {
    x: Math.round(p.x),
    y: Math.round(p.y),
    width: Math.max(1, Math.round(p.width)),
    height: Math.max(1, Math.round(p.height)),
  }
}

/** Where the window goes: the whole display holding the rectangle, or the rectangle itself. */
export function showBounds(p: ShowPlacement): Electron.Rectangle {
  const rect = placementBounds(p)
  return p.mode === 'screen' ? screen.getDisplayMatching(rect).bounds : rect
}

/**
 * Opens the show window for the editor's document at `slide` (0-based) and
 * returns its webContents. A show already running for this editor is replaced.
 */
export function startRemoteShow(
  editor: WebContents,
  slide: number,
  placement: ShowPlacement,
): WebContents | null {
  const session = sessions.get(editor.id)
  if (!session) return null
  stopRemoteShow(editor)
  const bounds = showBounds(placement)
  const win = new BrowserWindow({
    ...bounds,
    frame: false,
    // borderless windows may cover the menu bar only with this on macOS
    enableLargerThanScreen: placement.mode === 'screen',
    show: false,
    resizable: placement.mode === 'window',
    hasShadow: placement.mode === 'window',
    skipTaskbar: true,
    backgroundColor: '#000000',
    title: 'DT Office',
    webPreferences: {
      preload: runtime.preloadPath,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  })
  const wcId = win.webContents.id
  sessions.set(wcId, session)
  viewerWcIds.add(wcId)
  remoteShows.set(editor.id, win)
  const forget = () => {
    if (remoteShows.get(editor.id) === win) remoteShows.delete(editor.id)
  }
  if (!watchedEditors.has(editor)) {
    watchedEditors.add(editor)
    const editorId = editor.id
    editor.once('destroyed', () => {
      const open = remoteShows.get(editorId)
      remoteShows.delete(editorId)
      if (open && !open.isDestroyed()) open.close()
    })
  }
  win.once('ready-to-show', () => {
    if (win.isDestroyed()) return
    // Screen mode: a borderless window over the whole display, above its menu
    // bar even while another app is in front (no simpleFullScreen: that changes
    // the active app's menu bar and Dock). DT Show's own audience window, at the
    // same level and ordered later, still covers it for black-out.
    if (placement.mode === 'screen') win.setAlwaysOnTop(true, 'status')
    win.setBounds(bounds)
    win.showInactive()
  })
  win.on('closed', () => {
    sessions.delete(wcId)
    viewerWcIds.delete(wcId)
    forget()
  })
  void win.loadURL(
    rendererUrl(runtime.rendererDevUrl, 'slides', { mode: 'show', slide: String(slide) }),
  )
  return win.webContents
}
