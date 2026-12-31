/**
 * Commands over several selected table cells. `selection.from/to` of such a
 * selection describe one cell only, so every command here once changed a
 * single cell while all of them were highlighted.
 */
import { Editor } from '@tiptap/core'
import { NodeSelection } from '@tiptap/pm/state'
import { CellSelection } from '@tiptap/pm/tables'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { runUiOps, scopeOfSelection } from '../src/renderer/ai/ops'
import { getSelectionScope } from '../src/renderer/ai/protocol'
import type { StyleUpsert } from '@dtoffice/docx-engine'
import {
  applyParagraphStyle,
  applyParagraphStyleId,
  setParaAttrs,
} from '../src/renderer/components/ribbon-tabs'
import { handleDocsControl } from '../src/renderer/control'
import { applyCase, selectionText } from '../src/renderer/editor/case-transform'
import { addCommentToSelection } from '../src/renderer/editor/comments'
import {
  selectionHasBidi,
  setParagraphDirection,
  setSelectionAlign,
} from '../src/renderer/editor/direction'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { stepParagraphIndent } from '../src/renderer/editor/indent'
import { selectedFonts, selectedSizeMixed } from '../src/renderer/editor/text-style-resolve'
import { selectedWordCount } from '../src/renderer/word-count'

const para = (text: string) => ({ type: 'docParagraph', content: [{ type: 'text', text }] })
const cell = (text: string) => ({ type: 'docTableCell', attrs: {}, content: [para(text)] })
const row = (...texts: string[]) => ({
  type: 'docTableRow',
  attrs: {},
  content: texts.map(cell),
})

let editor: Editor

const cellPos = (text: string) => {
  let at = -1
  editor.state.doc.descendants((node, pos) => {
    if (node.type.name === 'docTableCell' && node.textContent === text) at = pos
  })
  return at
}
const pick = (from: string, to: string) =>
  editor.view.dispatch(
    editor.state.tr.setSelection(
      CellSelection.create(editor.state.doc, cellPos(from), cellPos(to)),
    ),
  )
/** texts of the paragraphs a predicate holds for, in document order */
const where = (test: (attrs: Record<string, unknown>, type: string) => boolean) => {
  const out: string[] = []
  editor.state.doc.descendants((node) => {
    if (node.isTextblock && test(node.attrs, node.type.name)) out.push(node.textContent)
  })
  return out
}
const SELECTED = ['a one', 'b two', 'd four', 'e five']

beforeEach(() => {
  editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: {
      type: 'doc',
      content: [
        {
          type: 'docTable',
          attrs: {},
          content: [row('a one', 'b two', 'c three'), row('d four', 'e five', 'f six')],
        },
        para('after'),
      ],
    } as never,
  })
})
afterEach(() => editor.destroy())

// the drag ends in the first cell or in the last one: the head differs, the result must not
describe.each([
  ['dragged down', 'a one', 'e five'],
  ['dragged up', 'e five', 'a one'],
])('commands on a 2×2 block of cells, %s', (_name, from, to) => {
  beforeEach(() => pick(from, to))

  it('aligns every selected cell in one undo step', () => {
    setSelectionAlign(editor, 'right')
    expect(where((a) => a.align === 'right')).toEqual(SELECTED)
    editor.commands.undo()
    expect(where((a) => a.align === 'right')).toEqual([])
  })

  it('sets the writing direction of every selected cell', () => {
    expect(selectionHasBidi(editor)).toBe(false)
    setParagraphDirection(editor, 'rtl')
    expect(where((a) => a.bidi === true)).toEqual(SELECTED)
  })

  it('sees a right-to-left paragraph in any selected cell', () => {
    pick('b two', 'b two')
    setParagraphDirection(editor, 'rtl')
    pick(from, to)
    expect(selectionHasBidi(editor)).toBe(true)
  })

  it('sets line spacing and indents on every selected cell', () => {
    setParaAttrs(editor, { lineSpacing: 2 })
    expect(where((a) => a.lineSpacing === 2)).toEqual(SELECTED)
    stepParagraphIndent(editor, 1)
    expect(where((a) => Number(a.indentLeft) > 0)).toEqual(SELECTED)
  })

  it('keeps the cells a ribbon field was opened for, after the selection moved on', () => {
    const target = scopeOfSelection(editor.state.selection)
    editor.commands.setTextSelection(cellPos('f six') + 2)
    setParaAttrs(editor, { spaceAfter: 200 }, target)
    expect(where((a) => a.spaceAfter === 200)).toEqual(SELECTED)
  })

  it('sets outline level and paragraph style on every selected cell', () => {
    applyParagraphStyleId(editor, 'Quote', null)
    expect(where((a) => a.styleId === 'Quote')).toEqual(SELECTED)
    runUiOps(editor, [{ op: 'setOutlineLevel', target: { scope: 'selection' }, level: 2 }])
    // cells hold no heading nodes, the level sits on the paragraph
    expect(where((a) => a.outlineLevel === 2)).toEqual(SELECTED)
    runUiOps(editor, [{ op: 'setOutlineLevel', target: { scope: 'selection' }, level: 0 }])
    expect(where((a) => a.outlineLevel != null)).toEqual([])
  })

  it('changes case in every selected cell and keeps them selected', () => {
    expect(selectionText(editor)).toBe(SELECTED.join('\n'))
    applyCase(editor, 'upper')
    expect(where(() => true)).toEqual([
      'A ONE',
      'B TWO',
      'c three',
      'D FOUR',
      'E FIVE',
      'f six',
      'after',
    ])
    expect(editor.state.selection).toBeInstanceOf(CellSelection)
    expect(selectionText(editor)).toBe('A ONE\nB TWO\nD FOUR\nE FIVE')
  })

  it('comments the text of every selected cell', () => {
    addCommentToSelection(editor, '7')
    const texts: string[] = []
    editor.state.doc.descendants((node) => {
      if (node.marks.some((mark) => mark.type.name === 'comment')) texts.push(node.text!)
    })
    expect(texts).toEqual(SELECTED)
  })

  it('counts and reports the words of every selected cell', () => {
    expect(selectedWordCount(editor.state.doc, editor.state.selection)).toBe(8)
    const reply = handleDocsControl({ cmd: 'selection' } as never, editor, true)
    expect(reply).toMatchObject({ result: { text: SELECTED.join('\n'), collapsed: false } })
    expect(getSelectionScope(editor).parts).toHaveLength(4)
  })

  it('reads mixed sizes and fonts across the cells', () => {
    expect(selectedSizeMixed(editor)).toBe(false)
    pick('b two', 'b two')
    editor.commands.setMark('docTextStyle', { sizeHalfPoints: 40, fontAscii: 'Arial' })
    pick(from, to)
    expect(selectedSizeMixed(editor)).toBe(true)
    expect(selectedFonts(editor).fontLatin).toBeNull()
  })
})

it('changes case in a table selected by its handle and keeps it selected', () => {
  editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, 0)))
  applyCase(editor, 'upper')
  expect(
    where((_a, type) => type === 'docParagraph')
      .slice(0, 6)
      .join(),
  ).toBe('A ONE,B TWO,C THREE,D FOUR,E FIVE,F SIX')
  expect(editor.state.selection).toBeInstanceOf(NodeSelection)
})

it('a heading in a cell brings the style the document does not define yet', () => {
  const defined: StyleUpsert[] = []
  const define = (up: StyleUpsert) => {
    defined.push(up)
    return null
  }
  pick('a one', 'e five')
  applyParagraphStyle(editor, 'h2', new Map(), define)
  expect(where((a) => a.styleId === 'Heading2')).toEqual(SELECTED)
  expect(defined.map((up) => up.styleId)).toEqual(['Heading2'])

  // outside a table the heading node says it all; saving adds the style
  editor.commands.setTextSelection(editor.state.doc.content.size - 2)
  applyParagraphStyle(editor, 'h1', new Map(), define)
  expect(where((a, type) => type === 'docHeading' && a.styleId === null)).toEqual(['after'])
  expect(defined).toHaveLength(1)
})
