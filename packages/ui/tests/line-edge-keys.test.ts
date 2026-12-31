// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { moveCaretToLineEdge } from '../src/line-edge-keys'

const modify = vi.fn()
// jsdom has no layout
Range.prototype.getBoundingClientRect = () => ({ top: 0, bottom: 0, height: 0 }) as DOMRect

function press(init: KeyboardEventInit, isMac = true) {
  document.body.innerHTML =
    '<div id="editor" contenteditable="true"><p>text</p></div><p id="out"></p>'
  const root = document.getElementById('editor')!
  vi.spyOn(document, 'getSelection').mockReturnValue({
    focusNode: root.querySelector('p')!.firstChild,
    focusOffset: 2,
    modify,
  } as unknown as Selection)
  const event = new KeyboardEvent('keydown', { cancelable: true, ...init })
  return { taken: moveCaretToLineEdge(event, root, isMac), event, root }
}

describe('moveCaretToLineEdge', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    modify.mockClear()
  })

  it('moves to the edge of the line, and of the document with Cmd or Ctrl', () => {
    expect(press({ key: 'Home' }).taken).toBe(true)
    expect(press({ key: 'End', metaKey: true }).event.defaultPrevented).toBe(true)
    expect(press({ key: 'End', shiftKey: true, ctrlKey: true }).taken).toBe(true)
    expect(modify.mock.calls).toEqual([
      ['move', 'backward', 'lineboundary'],
      ['move', 'forward', 'documentboundary'],
      ['extend', 'forward', 'documentboundary'],
    ])
  })

  it('leaves other keys, other platforms and other fields alone', () => {
    expect(press({ key: 'ArrowLeft' }).taken).toBe(false)
    expect(press({ key: 'Home', altKey: true }).taken).toBe(false)
    expect(press({ key: 'Home' }, false).taken).toBe(false)
    const { event } = press({ key: 'Home' })
    modify.mockClear()
    expect(moveCaretToLineEdge(event, document.getElementById('out')!, true)).toBe(false)
    expect(modify).not.toHaveBeenCalled()
  })
})
