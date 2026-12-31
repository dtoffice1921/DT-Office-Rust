import { Editor } from '@tiptap/core'
import { NodeSelection } from '@tiptap/pm/state'
import { CellSelection } from '@tiptap/pm/tables'
import { describe, expect, it } from 'vitest'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { applyPainterFormat, type PainterFormat } from '../src/renderer/components/Ribbon'

const para = (text: string) => ({
  type: 'docParagraph',
  attrs: {},
  content: [{ type: 'text', text }],
})

const HEADING: PainterFormat = {
  marks: [],
  block: { type: 'docHeading', attrs: { level: 1, styleId: 'Heading1' } },
}

const types = (editor: Editor) => editor.state.doc.content.content.map((n) => n.type.name)

describe('format painter undo grouping', () => {
  it('undoes quick strokes on neighbouring paragraphs one at a time', () => {
    const editor = new Editor({
      element: document.createElement('div'),
      extensions: editorExtensions,
      content: {
        type: 'doc',
        content: [para('alpha one'), para('beta two'), para('gamma')],
      } as never,
    })
    applyPainterFormat(editor, HEADING, { from: 1, to: 6 }, 1)
    applyPainterFormat(editor, HEADING, { from: 12, to: 16 }, 12)
    expect(types(editor)).toEqual(['docHeading', 'docHeading', 'docParagraph'])
    editor.commands.undo()
    expect(types(editor)).toEqual(['docHeading', 'docParagraph', 'docParagraph'])
    editor.commands.undo()
    expect(types(editor)).toEqual(['docParagraph', 'docParagraph', 'docParagraph'])
    editor.destroy()
  })
})

describe('format painter on table cells', () => {
  const cell = (text: string) => ({ type: 'docTableCell', attrs: {}, content: [para(text)] })
  const row = (...texts: string[]) => ({ type: 'docTableRow', attrs: {}, content: texts.map(cell) })
  const BOLD_RIGHT: PainterFormat = {
    marks: [{ type: 'bold', attrs: {} }],
    block: { type: 'docParagraph', attrs: { align: 'right' } },
  }
  const open = () =>
    new Editor({
      element: document.createElement('div'),
      extensions: editorExtensions,
      content: {
        type: 'doc',
        content: [
          { type: 'docTable', attrs: {}, content: [row('a', 'b', 'c'), row('d', 'e', 'f')] },
          para('after'),
        ],
      } as never,
    })
  const painted = (editor: Editor) => {
    const out: string[] = []
    editor.state.doc.descendants((node) => {
      if (!node.isTextblock || node.attrs.align !== 'right') return
      if (node.firstChild?.marks.some((mark) => mark.type.name === 'bold'))
        out.push(node.textContent)
    })
    return out.join('')
  }
  const cellPos = (editor: Editor, text: string) => {
    let at = -1
    editor.state.doc.descendants((node, pos) => {
      if (node.type.name === 'docTableCell' && node.textContent === text) at = pos
    })
    return at
  }

  it('brushes every selected cell, not only the one the drag ended in', () => {
    const editor = open()
    const { doc, tr } = editor.state
    const cells = CellSelection.create(doc, cellPos(editor, 'a'), cellPos(editor, 'e'))
    editor.view.dispatch(tr.setSelection(cells))
    applyPainterFormat(editor, BOLD_RIGHT, null, null)
    expect(painted(editor)).toBe('abde')
    expect(editor.state.selection).toBeInstanceOf(CellSelection)
    editor.commands.undo()
    expect(painted(editor)).toBe('')
    editor.destroy()
  })

  it('brushes the whole table selected by its handle', () => {
    const editor = open()
    const { doc, tr } = editor.state
    editor.view.dispatch(tr.setSelection(NodeSelection.create(doc, 0)))
    applyPainterFormat(editor, BOLD_RIGHT, null, null)
    expect(painted(editor)).toBe('abcdef')
    editor.destroy()
  })
})
