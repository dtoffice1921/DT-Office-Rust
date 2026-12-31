// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Engine, Layer } from '@univerjs/engine-render'
import { IDLE_POLL_MS, QUIET_FRAMES, installIdleRenderLoop } from '../src/renderer/idle-render-loop'

/** the loop members only: a real Engine needs a canvas */
function fakeEngine() {
  const engine = Object.create(Engine.prototype) as Record<string, unknown> & Engine
  Object.assign(engine, {
    renderEvenInBackground: true,
    _renderFrameTasks: [],
    _renderingQueueLaunched: false,
    _beginFrame: vi.fn(),
    _endFrame: vi.fn(),
  })
  return engine
}

const markDirty = (engine: Engine | null, state?: boolean) => {
  const layer = Object.create(Layer.prototype) as Layer
  Object.assign(layer, {
    _scene: { getParent: () => ({ classType: 'Engine' }), getEngine: () => engine },
  })
  layer.makeDirty(state)
}

describe('idle render loop', () => {
  let engine: ReturnType<typeof fakeEngine>
  const paint = vi.fn()
  const frames = (n: number) => vi.advanceTimersByTime(n * 16)

  beforeEach(() => {
    vi.useFakeTimers()
    installIdleRenderLoop()
    paint.mockClear()
    engine = fakeEngine()
    engine.runRenderLoop(paint)
  })
  afterEach(() => {
    engine.stopRenderLoop(paint)
    vi.useRealTimers()
  })

  it('stops asking for frames once nothing changes', () => {
    frames(QUIET_FRAMES + 20)
    expect(paint.mock.calls.length).toBeLessThanOrEqual(QUIET_FRAMES + 2)
    paint.mockClear()
    vi.advanceTimersByTime(10 * IDLE_POLL_MS)
    expect(paint.mock.calls.length).toBeGreaterThan(5)
    expect(paint.mock.calls.length).toBeLessThanOrEqual(10)
  })

  it('paints on the next frame when a layer becomes dirty', () => {
    frames(QUIET_FRAMES + 5)
    paint.mockClear()
    markDirty(engine)
    frames(2)
    expect(paint).toHaveBeenCalled()
  })

  it('keeps painting for as long as an animation marks its layer', () => {
    paint.mockImplementation(() => markDirty(engine))
    frames(QUIET_FRAMES + 40)
    expect(paint.mock.calls.length).toBeGreaterThanOrEqual(QUIET_FRAMES + 38)
    paint.mockReset()
  })

  it('wakes only the engine of the dirty layer, or all when it has none', () => {
    const other = fakeEngine()
    const paintOther = vi.fn()
    other.runRenderLoop(paintOther)
    frames(QUIET_FRAMES + 5)
    paint.mockClear()
    paintOther.mockClear()
    markDirty(other)
    frames(2)
    expect(paintOther).toHaveBeenCalled()
    expect(paint).not.toHaveBeenCalled()
    markDirty(null)
    frames(2)
    expect(paint).toHaveBeenCalled()
    other.stopRenderLoop(paintOther)
  })

  it('is not woken by a layer being marked clean, which every paint does', () => {
    frames(QUIET_FRAMES + 5)
    paint.mockClear()
    markDirty(engine, false)
    frames(5)
    expect(paint).not.toHaveBeenCalled()
  })

  it('stops for good, awake or idle, and can start again', () => {
    frames(QUIET_FRAMES + 5)
    engine.stopRenderLoop(paint)
    paint.mockClear()
    markDirty(engine)
    vi.advanceTimersByTime(5 * IDLE_POLL_MS)
    expect(paint).not.toHaveBeenCalled()

    engine.runRenderLoop(paint)
    frames(3)
    expect(paint.mock.calls.length).toBeGreaterThanOrEqual(2)
    expect(paint.mock.calls.length).toBeLessThanOrEqual(4)
  })
})
