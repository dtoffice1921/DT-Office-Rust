import type { App, WebContents } from 'electron'

/**
 * A page's first load can hang before any response arrives. Seen on macOS on the
 * first launch after an update: the new ad-hoc signature makes macOS ask for
 * Keychain access again, and the navigation started while that prompt was open
 * never continued after it was answered. The window stayed white until the page
 * was loaded again. So a first load of one of our own pages that has not
 * committed after a few seconds is stopped and started over.
 */
export const FIRST_RETRY_MS = 4000
/** Later tries wait longer, but short enough to follow soon after the prompt is answered. */
export const NEXT_RETRY_MS = 8000

type LoadUrl = WebContents['loadURL']

/** Our packaged renderers only: a slow web page or dev server is not a hang. */
export function isLocalPage(url: string): boolean {
  return /^(?:file|genoffice-[a-z0-9-]+):/i.test(url)
}

export function retryStalledFirstLoad(wc: WebContents): void {
  const load: LoadUrl = wc.loadURL.bind(wc)
  let latest = 0
  const start: LoadUrl = async (url, options) => {
    const call = ++latest
    if (!isLocalPage(url) || wc.getURL() !== '') return load(url, options)
    for (let wait = FIRST_RETRY_MS; ; wait = NEXT_RETRY_MS) {
      const attempt = load(url, options)
      const stalled = await stalls(wc, attempt, wait)
      // a newer loadURL owns the page now: starting this one over would replace it
      if (!stalled || call !== latest || wc.isDestroyed()) return attempt
      attempt.catch(() => {}) // rejects with ERR_ABORTED once stopped
      console.warn('[shell] a page did not start loading in time; loading it again')
      wc.stop()
    }
  }
  wc.loadURL = (url, options) => {
    const done = start(url, options)
    // as Electron's own loadURL does: most callers do not wait, and a page closed
    // while it loads is no unhandled rejection
    done.catch(() => {})
    return done
  }
}

/** True when `attempt` neither settled nor committed its navigation within `ms`. */
function stalls(wc: WebContents, attempt: Promise<void>, ms: number): Promise<boolean> {
  return new Promise((resolve) => {
    const finish = (stalled: boolean) => {
      clearTimeout(timer)
      if (!wc.isDestroyed()) {
        wc.removeListener('did-navigate', started)
        wc.removeListener('destroyed', started)
      }
      resolve(stalled)
    }
    const started = () => finish(false)
    const timer = setTimeout(() => finish(true), ms)
    wc.once('did-navigate', started)
    wc.once('destroyed', started)
    attempt.then(started, started)
  })
}

export function installStalledLoadRetry(app: App): void {
  app.on('web-contents-created', (_event, wc) => retryStalledFirstLoad(wc))
}
