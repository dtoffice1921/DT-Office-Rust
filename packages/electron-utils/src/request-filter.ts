/**
 * Network filters for single hidden windows. Electron keeps one
 * `onBeforeRequest` listener per session, the last one set, and hidden windows
 * share the default session: every filter has to go through this one listener,
 * or the newest silently switches the others off.
 */
export interface RequestFilter {
  /** May this window load `url`? */
  allows(url: string): boolean
  /** May a redirect answered with these headers be followed? */
  allowsRedirect?(url: string, headers: Record<string, string | string[]> | undefined): boolean
}

interface RequestDetails {
  url: string
  statusCode?: number
  responseHeaders?: Record<string, string | string[]>
  webContentsId?: number
}

type RequestHook = (
  listener: (details: RequestDetails, callback: (response: { cancel?: boolean }) => void) => void,
) => void

export interface FilteredSession {
  webRequest: { onBeforeRequest: RequestHook; onHeadersReceived?: RequestHook }
}

const sessions = new WeakMap<object, Map<number, RequestFilter>>()

/** Filters what the window with this webContents id may load. Returns a function that ends it. */
export function filterRequests(
  session: FilteredSession,
  webContentsId: number,
  filter: RequestFilter,
): () => void {
  let filters = sessions.get(session)
  if (!filters) {
    const registered = new Map<number, RequestFilter>()
    filters = registered
    sessions.set(session, registered)
    const filterOf = (details: RequestDetails): RequestFilter | undefined =>
      details.webContentsId === undefined ? undefined : registered.get(details.webContentsId)
    session.webRequest.onBeforeRequest((details, callback) => {
      const active = filterOf(details)
      callback(active ? { cancel: !active.allows(details.url) } : {})
    })
    session.webRequest.onHeadersReceived?.((details, callback) => {
      const status = details.statusCode ?? 0
      const refused =
        status >= 300 &&
        status < 400 &&
        filterOf(details)?.allowsRedirect?.(details.url, details.responseHeaders) === false
      callback(refused ? { cancel: true } : {})
    })
  }
  const active = filters
  active.set(webContentsId, filter)
  return () => {
    if (active.get(webContentsId) === filter) active.delete(webContentsId)
  }
}
