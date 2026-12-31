import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { Editor } from '@tiptap/core'
import { buildExtensions } from '../src/renderer/editor/extensions'
import { Ribbon } from '../src/renderer/components/Ribbon'

vi.mock('../src/renderer/ai/AiPanel', () => ({ GensparkMark: () => null }))

beforeEach(() => vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true))
const cleanups: Array<() => void> = []
afterEach(() => {
  cleanups.splice(0).forEach((cleanup) => cleanup())
  vi.unstubAllGlobals()
})

function mount(content: string): Editor {
  const host = document.createElement('div')
  const container = document.createElement('div')
  document.body.append(container, host)
  const editor = new Editor({
    element: host,
    extensions: buildExtensions({
      slashController: { onOpen() {}, onUpdate() {}, onKeyDown: () => false, onClose() {} },
      slashItems: () => [],
    }),
    content,
  })
  // jsdom has no layout
  vi.spyOn(editor.view, 'coordsAtPos').mockReturnValue({ left: 9, right: 9, top: 5, bottom: 20 })
  const root = createRoot(container)
  act(() => root.render(createElement(Ribbon, { editor, disabled: false } as never)))
  cleanups.push(() => {
    act(() => root.unmount())
    editor.destroy()
    container.remove()
    host.remove()
  })
  return editor
}

const box = () => document.querySelector<HTMLElement>('.rb-link-pop')
function pressModK(editor: Editor): boolean {
  const event = new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true })
  let handled = false
  act(() => {
    handled = editor.view.someProp('handleKeyDown', (f) => f(editor.view, event)) === true
  })
  return handled
}
function enter(address: string): void {
  const input = box()!.querySelector('input')!
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, address)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  act(() => {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
  })
}

describe('the link shortcut', () => {
  it('links the selected text through the box beside the caret', () => {
    const editor = mount('<p>see the docs</p>')
    editor.commands.setTextSelection({ from: 9, to: 13 })
    expect(pressModK(editor)).toBe(true)
    expect(box()!.style.top).toBe('24px')
    enter('https://example.com')
    expect(editor.getHTML()).toMatch(/see the <a [^>]*href="https:\/\/example.com"[^>]*>docs<\/a>/)
    expect(box()).toBeNull()
  })

  it('writes the address itself when no text is selected', () => {
    const editor = mount('<p>see </p>')
    editor.commands.setTextSelection(5)
    pressModK(editor)
    enter('https://example.com')
    expect(editor.getHTML()).toMatch(/<a [^>]*>https:\/\/example.com<\/a>/)
  })

  it('removes the link the caret stands in', () => {
    const editor = mount('<p><a href="https://example.com">docs</a></p>')
    editor.commands.setTextSelection({ from: 1, to: 5 })
    pressModK(editor)
    expect(box()).toBeNull()
    expect(editor.getHTML()).toBe('<p>docs</p>')
  })
})
