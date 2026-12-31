import { describe, expect, it } from 'vitest'
import { hardenHiddenPrintWebContents } from '../src/hidden-print-guard'
import { filterRequests, type FilteredSession } from '../src/request-filter'

/** Like Electron: a hook has one listener, the last one set. */
function fakeSession() {
  let before: Parameters<FilteredSession['webRequest']['onBeforeRequest']>[0] | undefined
  const session: FilteredSession = {
    webRequest: { onBeforeRequest: (listener) => (before = listener) },
  }
  const cancelled = (webContentsId: number | undefined, url: string): boolean => {
    let result: { cancel?: boolean } = {}
    before?.({ url, webContentsId }, (response) => (result = response))
    return result.cancel === true
  }
  return { session, cancelled }
}

describe('filterRequests', () => {
  it('keeps the filters of several hidden windows in one session', () => {
    const { session, cancelled } = fakeSession()
    const print = hardenHiddenPrintWebContents(
      { id: 1, session },
      { allowedSchemes: [], allowPublicHttps: true },
    )
    const stop = filterRequests(session, 2, { allows: (url) => url.startsWith('data:') })

    expect(cancelled(1, 'http://127.0.0.1:3000/')).toBe(true)
    expect(cancelled(1, 'https://example.com/a.css')).toBe(false)
    expect(cancelled(2, 'https://example.com/a.css')).toBe(true)
    expect(cancelled(2, 'data:,x')).toBe(false)
    // other windows are not filtered
    expect(cancelled(3, 'http://127.0.0.1:3000/')).toBe(false)
    expect(cancelled(undefined, 'http://127.0.0.1:3000/')).toBe(false)

    stop()
    expect(cancelled(2, 'https://example.com/a.css')).toBe(false)
    expect(cancelled(1, 'http://127.0.0.1:3000/')).toBe(true)
    print.dispose()
    expect(cancelled(1, 'http://127.0.0.1:3000/')).toBe(false)
  })
})
