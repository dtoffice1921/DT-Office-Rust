/**
 * Stands in for RxJS `bufferTime(ms)` inside Univer (see electron.vite.config.ts).
 * RxJS emits a buffer every `ms` whether or not anything arrived, so an open
 * workbook ran five timers, over a hundred ticks a second, for empty arrays that
 * every one of these pipes then filters out. This one starts its timer with the
 * first value and rests when the buffer is delivered.
 */
import { Observable, type OperatorFunction } from 'rxjs'

export function bufferOnDemand<T>(ms: number): OperatorFunction<T, T[]> {
  return (source) =>
    new Observable<T[]>((subscriber) => {
      let buffer: T[] = []
      let timer: ReturnType<typeof setTimeout> | null = null
      const flush = () => {
        timer = null
        const values = buffer
        buffer = []
        subscriber.next(values)
      }
      const subscription = source.subscribe({
        next: (value) => {
          buffer.push(value)
          timer ??= setTimeout(flush, ms)
        },
        error: (error) => subscriber.error(error),
        complete: () => {
          if (buffer.length > 0) flush()
          subscriber.complete()
        },
      })
      return () => {
        if (timer !== null) clearTimeout(timer)
        subscription.unsubscribe()
      }
    })
}
