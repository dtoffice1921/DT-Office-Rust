const IS_MAC = typeof navigator !== 'undefined' && navigator.platform.toLowerCase().includes('mac')

/**
 * Home and End in a document editor, as in Word: the edge of the line, or with
 * Cmd/Ctrl the edge of the document; Shift extends the selection. Chromium does
 * this itself on Windows and Linux, but on macOS it scrolls the page and leaves
 * the caret behind. Works on the browser's selection, so an editor sees the same
 * change as after an arrow key. Returns true when the key was taken.
 */
export function moveCaretToLineEdge(
  event: KeyboardEvent,
  root: HTMLElement,
  isMac: boolean = IS_MAC,
): boolean {
  if (!isMac || (event.key !== 'Home' && event.key !== 'End')) return false
  if (event.isComposing || event.altKey) return false
  const sel = root.ownerDocument.getSelection()
  if (!sel?.focusNode || !root.contains(sel.focusNode)) return false
  sel.modify(
    event.shiftKey ? 'extend' : 'move',
    event.key === 'Home' ? 'backward' : 'forward',
    event.metaKey || event.ctrlKey ? 'documentboundary' : 'lineboundary',
  )
  event.preventDefault()
  revealFocus(sel)
  return true
}

/** `modify` moves the caret without scrolling to it */
function revealFocus(sel: Selection): void {
  const node = sel.focusNode
  const el = node instanceof Element ? node : node?.parentElement
  if (!node || !el) return
  const range = el.ownerDocument.createRange()
  range.setStart(node, sel.focusOffset)
  let caret = range.getBoundingClientRect()
  if (!caret.height) caret = el.getBoundingClientRect()
  for (let box = el.parentElement; box; box = box.parentElement) {
    if (box.scrollHeight <= box.clientHeight) continue
    if (!/auto|scroll/.test(getComputedStyle(box).overflowY)) continue
    const view = box.getBoundingClientRect()
    if (caret.top < view.top) box.scrollTop -= view.top - caret.top + caret.height
    else if (caret.bottom > view.bottom) box.scrollTop += caret.bottom - view.bottom + caret.height
    return
  }
}
