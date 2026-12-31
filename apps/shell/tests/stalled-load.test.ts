import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  FIRST_RETRY_MS,
  isLocalPage,
  NEXT_RETRY_MS,
  retryStalledFirstLoad,
} from '../src/main/stalled-load'

const PAGE = 'file:///app/index.html'

/** A webContents whose loads hang until `commit` (or a rejection on `stop`). */
function fakePage() {
  const events = new EventEmitter()
  let url = ''
  let pending: { resolve(): void; reject(e: Error): void; url: string } | null = null
  const load = vi.fn(
    (target: string) =>
      new Promise<void>((resolve, reject) => {
        pending = { resolve, reject, url: target }
      }),
  )
  const stop = vi.fn(() => {
    pending?.reject(new Error('ERR_ABORTED'))
    pending = null
  })
  const wc = Object.assign(events, {
    loadURL: load,
    stop,
    getURL: () => url,
    isDestroyed: () => false,
  }) as unknown as WebContents
  retryStalledFirstLoad(wc)
  return {
    wc,
    load,
    stop,
    commit() {
      url = pending!.url
      events.emit('did-navigate')
    },
    finish: () => pending!.resolve(),
    fail: () => pending!.reject(new Error('ERR_FILE_NOT_FOUND')),
  }
}

describe('stalled first load', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.spyOn(console, 'warn').mockImplementation(() => {})
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('starts a load that never gets a response over until one commits', async () => {
    const page = fakePage()
    const done = page.wc.loadURL(PAGE)
    await vi.advanceTimersByTimeAsync(FIRST_RETRY_MS)
    expect(page.load).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(NEXT_RETRY_MS)
    expect(page.load).toHaveBeenCalledTimes(3)
    page.commit()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(page.load).toHaveBeenCalledTimes(3)
    page.finish()
    await expect(done).resolves.toBeUndefined()
  })

  it('leaves a page alone once it has committed, however long it then takes', async () => {
    const page = fakePage()
    void page.wc.loadURL(PAGE)
    page.commit()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(page.load).toHaveBeenCalledTimes(1)
    expect(page.stop).not.toHaveBeenCalled()
  })

  it('passes a real failure on without trying again', async () => {
    const page = fakePage()
    const done = page.wc.loadURL(PAGE)
    page.fail()
    await expect(done).rejects.toThrow('ERR_FILE_NOT_FOUND')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(page.load).toHaveBeenCalledTimes(1)
  })

  it('leaves no unhandled rejection when nobody waits for a load that fails', async () => {
    const unhandled = vi.fn()
    process.on('unhandledRejection', unhandled)
    try {
      const page = fakePage()
      void page.wc.loadURL(PAGE)
      page.fail()
      vi.useRealTimers()
      await new Promise((resolve) => setTimeout(resolve, 20))
      expect(unhandled).not.toHaveBeenCalled()
    } finally {
      process.off('unhandledRejection', unhandled)
    }
  })

  it('does not bring back a page that a newer load replaced', async () => {
    const page = fakePage()
    void page.wc.loadURL(PAGE).catch(() => {})
    await vi.advanceTimersByTimeAsync(1000)
    void page.wc.loadURL('file:///app/other.html')
    await vi.advanceTimersByTimeAsync(FIRST_RETRY_MS)
    expect(page.load.mock.calls.map(([url]) => url)).toEqual([
      PAGE,
      'file:///app/other.html',
      'file:///app/other.html',
    ])
  })

  it('only covers our own packaged pages', async () => {
    expect(isLocalPage('genoffice-app://slides/index.html')).toBe(true)
    expect(isLocalPage('http://localhost:5199/')).toBe(false)
    const page = fakePage()
    void page.wc.loadURL('https://example.com/')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(page.load).toHaveBeenCalledTimes(1)
  })
})
