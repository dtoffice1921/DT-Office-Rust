/**
 * Univer redraws on every animation frame for as long as a workbook is open:
 * three engines (grid, cell editor, formula bar), 180 callbacks a second, even
 * when nothing changed and the tab is in the background. A frame only paints
 * when a layer was marked dirty, so the loop can stop between changes:
 *
 * - `Layer.makeDirty` is the one way a layer becomes dirty, so it wakes the loops;
 * - a slow poll covers a layer that is born dirty and never marked.
 */
import { Engine, Layer } from '@univerjs/engine-render'

/** frames without a change before a loop goes idle; an animation marks its layer on every one */
export const QUIET_FRAMES = 3
export const IDLE_POLL_MS = 1000

/** the private members of Univer's Engine that its own loop uses */
interface EngineLoopMembers {
  renderEvenInBackground: boolean
  _renderFrameTasks: unknown[]
  _renderingQueueLaunched: boolean
  _renderStartTime: number
  _beginFrame(timestamp: number): void
  _renderFrame(timestamp: number): void
  _endFrame(timestamp: number): void
}

interface Loop {
  frame: number
  timer: number
  quiet: number
}

const loops = new Map<EngineLoopMembers, Loop>()

function requestTick(engine: EngineLoopMembers, loop: Loop): void {
  loop.frame = window.requestAnimationFrame((timestamp) => tick(engine, loop, timestamp))
}

function stop(engine: EngineLoopMembers): void {
  const loop = loops.get(engine)
  engine._renderingQueueLaunched = false
  if (!loop) return
  loops.delete(engine)
  window.cancelAnimationFrame(loop.frame)
  window.clearTimeout(loop.timer)
}

function tick(engine: EngineLoopMembers, loop: Loop, timestamp: number): void {
  loop.frame = 0
  if (engine.renderEvenInBackground && engine._renderFrameTasks.length > 0) {
    engine._beginFrame(timestamp)
    engine._renderFrame(timestamp)
    engine._endFrame(timestamp)
  }
  // a frame task may have stopped this loop, or started another
  if (loops.get(engine) !== loop) return
  if (engine._renderFrameTasks.length === 0) {
    stop(engine)
    return
  }
  loop.quiet += 1
  if (loop.quiet <= QUIET_FRAMES) {
    requestTick(engine, loop)
    return
  }
  loop.timer = window.setTimeout(() => {
    loop.timer = 0
    requestTick(engine, loop)
  }, IDLE_POLL_MS)
}

function wakeLoop(engine: EngineLoopMembers, loop: Loop): void {
  loop.quiet = 0
  if (!loop.timer) return
  window.clearTimeout(loop.timer)
  loop.timer = 0
  requestTick(engine, loop)
}

/** Only the engine that draws `layer`: the blinking caret of one must not redraw all three. */
function wakeFor(layer: Layer): void {
  const engine = layer.scene?.getEngine() as unknown as EngineLoopMembers | null | undefined
  const own = engine && loops.get(engine)
  if (own) wakeLoop(engine, own)
  else for (const [each, loop] of loops) wakeLoop(each, loop)
}

let installed = false

/** Must run before the first workbook: an engine already looping keeps its own loop. */
export function installIdleRenderLoop(): void {
  if (installed) return
  installed = true

  const engine = Engine.prototype as unknown as {
    startRenderLoop(this: EngineLoopMembers): void
    _cancelFrame(this: EngineLoopMembers): void
  }
  engine.startRenderLoop = function () {
    if (this._renderingQueueLaunched) return
    this._renderStartTime = performance.now()
    this._renderingQueueLaunched = true
    const loop: Loop = { frame: 0, timer: 0, quiet: 0 }
    loops.set(this, loop)
    requestTick(this, loop)
  }
  engine._cancelFrame = function () {
    stop(this)
  }

  const makeDirty = Layer.prototype.makeDirty
  Layer.prototype.makeDirty = function (this: Layer, state = true) {
    const result = makeDirty.call(this, state)
    if (state) wakeFor(this)
    return result
  }
}
