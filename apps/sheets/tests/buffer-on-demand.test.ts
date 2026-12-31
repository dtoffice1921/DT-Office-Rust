import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Subject } from 'rxjs'
import { bufferOnDemand } from '../src/renderer/buffer-on-demand'

describe('bufferOnDemand', () => {
  beforeEach(() => void vi.useFakeTimers())
  afterEach(() => void vi.useRealTimers())

  it('collects what arrives within the window and then rests', () => {
    const source = new Subject<number>()
    const seen: number[][] = []
    const subscription = source.pipe(bufferOnDemand(16)).subscribe((values) => seen.push(values))
    expect(vi.getTimerCount()).toBe(0)
    source.next(1)
    vi.advanceTimersByTime(10)
    source.next(2)
    vi.advanceTimersByTime(6)
    expect(seen).toEqual([[1, 2]])
    expect(vi.getTimerCount()).toBe(0)
    source.next(3)
    vi.advanceTimersByTime(16)
    expect(seen).toEqual([[1, 2], [3]])
    subscription.unsubscribe()
  })

  it('delivers the rest on completion and nothing after unsubscribing', () => {
    const first = new Subject<number>()
    const seen: number[][] = []
    const done = vi.fn()
    first.pipe(bufferOnDemand(16)).subscribe({ next: (v) => seen.push(v), complete: done })
    first.next(1)
    first.complete()
    expect(seen).toEqual([[1]])
    expect(done).toHaveBeenCalledTimes(1)

    const second = new Subject<number>()
    const subscription = second.pipe(bufferOnDemand(16)).subscribe((v) => seen.push(v))
    second.next(2)
    subscription.unsubscribe()
    vi.advanceTimersByTime(50)
    expect(seen).toEqual([[1]])
    expect(vi.getTimerCount()).toBe(0)
  })
})
