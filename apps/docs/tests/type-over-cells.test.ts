/** Typing with table cells selected, and the insert commands over a whole table. */
import { Editor } from '@tiptap/core'
import { NodeSelection } from '@tiptap/pm/state'
import { CellSelection } from '@tiptap/pm/tables'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { acceptAllRevisions, rejectAllRevisions } from '../src/renderer/editor/revisions'
import { insertRowsOrColumns } from '../src/renderer/editor/table-ops'

const cell = (text: string, marks: unknown[] = []) => ({
  type: 'docTableCell',
  attrs: {},
  content: [
    { type: 'docParagraph', attrs: { align: 'center' }, content: [{ type: 'text', text, marks }] },
  ],
})
const row = (...cells: unknown[]) => ({ type: 'docTableRow', attrs: {}, content: cells })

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
const pickTable = () =>
  editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, 0)))
/** rows of cell texts; '' = the document no longer starts with the table */
const grid = () => {
  const table = editor.state.doc.firstChild!
  if (table.type.name !== 'docTable') return ''
  const rows: string[] = []
  table.forEach((r) => {
    const cells: string[] = []
    r.forEach((c) => cells.push(c.textContent || '·'))
    rows.push(cells.join(' '))
  })
  return rows.join(' / ')
}
const type = (text: string) => {
  const { from, to } = editor.state.selection
  const handled = editor.view.someProp('handleTextInput', (f) =>
    f(editor.view, from, to, text, () => editor.state.tr.insertText(text)),
  )
  if (!handled) editor.view.dispatch(editor.state.tr.insertText(text))
}
const press = (init: KeyboardEventInit & { keyCode: number }) =>
  editor.view.dom.dispatchEvent(
    Object.defineProperty(new KeyboardEvent('keydown', { bubbles: true, ...init }), 'keyCode', {
      value: init.keyCode,
    }),
  )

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
          content: [
            row(cell('a', [{ type: 'bold' }]), cell('b'), cell('c')),
            row(cell('d'), cell('e'), cell('f')),
          ],
        },
        { type: 'docParagraph', content: [{ type: 'text', text: 'after' }] },
      ],
    } as never,
  })
})
afterEach(() => editor.destroy())

describe('typing over selected cells', () => {
  it.each([
    ['a', 'e'],
    ['e', 'a'],
  ])('empties them and writes in the first one (drag %s to %s)', (from, to) => {
    pick(from, to)
    type('x')
    type('y')
    expect(grid()).toBe('xy · c / · · f')
    const first = editor.state.doc.firstChild!.firstChild!.firstChild!.firstChild!
    expect(first.attrs.align).toBe('center')
    expect(first.firstChild!.marks.map((mark) => mark.type.name)).toEqual(['bold'])
  })

  it('keeps a table picked by its handle', () => {
    pickTable()
    type('x')
    expect(grid()).toBe('x · · / · · ·')
    editor.commands.undo()
    expect(grid()).toBe('a b c / d e f')
  })

  it('empties them before an input method starts composing', () => {
    pick('a', 'e')
    press({ key: 'v', keyCode: 229 })
    expect(grid()).toBe('· · c / · · f')
    expect(editor.state.selection.empty).toBe(true)
    expect(editor.state.selection.$from.node(-1).type.name).toBe('docTableCell')
    expect(editor.state.selection.$from.index(0)).toBe(0)
  })

  it('leaves shortcuts and a read-only document alone', () => {
    pick('a', 'e')
    press({ key: 'c', keyCode: 229, metaKey: true })
    editor.setEditable(false)
    press({ key: 'v', keyCode: 229 })
    expect(grid()).toBe('a b c / d e f')
  })
})

describe('inserting beside a table picked by its handle', () => {
  it.each([
    ['above', '· · · / · · · / a b c / d e f'],
    ['below', 'a b c / d e f / · · · / · · ·'],
    ['left', '· · · a b c / · · · d e f'],
    ['right', 'a b c · · · / d e f · · ·'],
  ] as const)('adds as many as are selected, %s', (where, expected) => {
    pickTable()
    insertRowsOrColumns(null, where, 600)(editor.state, editor.view.dispatch)
    expect(grid()).toBe(expected)
  })
})

describe('with changes tracked', () => {
  /** per cell its runs, [-deleted-] and [+inserted+]; ¶ between paragraphs, ¶- a deleted mark */
  const runs = () => {
    const out: string[] = []
    editor.state.doc.firstChild!.descendants((node) => {
      if (node.type.name !== 'docTableCell') return true
      let cellText = ''
      node.forEach((paragraph, _offset, index) => {
        paragraph.forEach((run) => {
          const has = (name: string) => run.marks.some((mark) => mark.type.name === name)
          cellText += has('del') ? `[-${run.text}-]` : has('ins') ? `[+${run.text}+]` : run.text
        })
        if (index < node.childCount - 1) cellText += paragraph.attrs.paraMarkDel ? '¶-' : '¶'
      })
      out.push(cellText)
      return false
    })
    return out.join(' | ')
  }
  const BEFORE = 'a | b | c | d | e | f'

  beforeEach(() => {
    const storage = editor.storage.trackChanges as { enabled: boolean; author: string }
    storage.enabled = true
    storage.author = 'Tester'
  })

  it('Delete strikes the text of every selected cell', () => {
    pick('a', 'e')
    press({ key: 'Delete', keyCode: 46 })
    expect(runs()).toBe('[-a-] | [-b-] | c | [-d-] | [-e-] | f')
    editor.commands.undo()
    expect(runs()).toBe(BEFORE)
  })

  it('typing strikes the old text and inserts the new one in the first cell', () => {
    pick('a', 'e')
    type('x')
    type('y')
    expect(runs()).toBe('[-a-][+xy+] | [-b-] | c | [-d-] | [-e-] | f')
    acceptAllRevisions(editor)
    expect(runs()).toBe('xy |  | c |  |  | f')
    editor.commands.undo()
    rejectAllRevisions(editor)
    expect(runs()).toBe(BEFORE)
  })

  it('covers a table picked by its handle', () => {
    pickTable()
    type('x')
    expect(runs()).toBe('[-a-][+x+] | [-b-] | [-c-] | [-d-] | [-e-] | [-f-]')
  })

  it('brings back every paragraph of a cell when rejected, leaves one when accepted', () => {
    const paragraph = (text: string) => ({
      type: 'docParagraph',
      attrs: {},
      content: text ? [{ type: 'text', text }] : [],
    })
    editor.view.dispatch(
      editor.state.tr
        .replaceWith(
          cellPos('a') + 1,
          cellPos('a') + editor.state.doc.nodeAt(cellPos('a'))!.nodeSize - 1,
          ['one', '', 'two'].map((text) => editor.schema.nodeFromJSON(paragraph(text))),
        )
        .setMeta('trackIgnore', true),
    )
    pick('onetwo', 'b')
    type('x')
    expect(runs()).toBe('[-one-][+x+]¶-¶-[-two-] | [-b-] | c | d | e | f')
    acceptAllRevisions(editor)
    expect(runs()).toBe('x |  | c | d | e | f')
    editor.commands.undo()
    rejectAllRevisions(editor)
    expect(runs()).toBe('one¶¶two | b | c | d | e | f')
  })
})
