import { afterEach, describe, expect, it } from 'vitest'
import { Editor } from '@tiptap/core'
import type { TableModel } from '@dtoffice/docx-engine'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { gapLedgerOf, GAP_BAND, setPageGaps } from '../src/renderer/editor/pagination-gaps'
import { nestedCutRow, type DomLineRectsFn } from '../src/renderer/pagination'

/** A page that ends between two rows of a table inside a cell turns with a real gap. */

const m = { marginTop: 96, marginBottom: 96, marginLeft: 90, marginRight: 90 }
let editor: Editor | undefined
afterEach(() => {
  editor?.destroy()
  editor = undefined
})

/** one outer cell holding a nested table of one-line rows, 20px each from y=100 */
function build(rowsHtml: string, outerCells = 1) {
  const block = document.createElement('div')
  block.innerHTML =
    `<table><tbody><tr class="outer"><td><p>Title</p><div class="doc-nested-table"><table><tbody>${rowsHtml}</tbody></table></div></td>` +
    '<td><p>beside</p></td>'.repeat(outerCells - 1) +
    '</tr></tbody></table>'
  const texts: Text[] = []
  const walk = document.createTreeWalker(block, NodeFilter.SHOW_TEXT)
  while (walk.nextNode()) texts.push(walk.currentNode as Text)
  const nested = texts.filter((t) => t.parentElement!.closest('.doc-nested-table'))
  const lines = nested.map((node, i) => {
    const offset = 100 + i * 20
    return { offset, bottom: offset + 18, left: 0, top: offset, node }
  })
  const at = (i: number) =>
    nestedCutRow(
      block,
      block.querySelector('.outer'),
      { node: nested[i], charOffset: 0 },
      100 + i * 20,
      1,
      (() => lines) as DomLineRectsFn,
    )
  return { at, rows: Array.from(block.querySelectorAll('.doc-nested-table tr')) }
}

describe('nestedCutRow', () => {
  it('finds the row the page starts with', () => {
    const { at, rows } = build('<tr><td>a</td></tr><tr><td>b</td></tr><tr><td>c</td></tr>')
    expect(at(1)).toBe(rows[1])
    expect(at(2)).toBe(rows[2])
  })

  it('refuses a cut inside a row and one crossed by a vertical merge', () => {
    const inside = build('<tr><td>a</td></tr><tr><td><p>b1</p><p>b2</p></td></tr>')
    expect(inside.at(2)).toBeNull()
    const merged = build('<tr><td rowspan="2">a</td><td>b</td></tr><tr><td>c</td></tr>')
    expect(merged.at(2)).toBeNull()
  })

  it('refuses a nested table that is itself crossed by a merge of the outer table', () => {
    const { at, rows } = build('<tr><td>a</td></tr><tr><td>b</td></tr>', 2)
    rows[0].closest('.outer')!.children[1].setAttribute('rowspan', '2')
    expect(at(1)).toBeNull()
  })
})

describe('page gap inside a nested table', () => {
  const cell = (text: string) => ({ paras: [text] })
  const model = {
    rows: [
      [cell('r0c0'), cell('r0c1')],
      [cell('r1c0'), cell('r1c1')],
      [cell('r2c0'), cell('r2c1')],
    ],
  } as unknown as TableModel

  const open = () => {
    editor = new Editor({
      element: document.createElement('div'),
      extensions: editorExtensions,
      content: {
        type: 'doc',
        content: [
          {
            type: 'docTable',
            content: [
              {
                type: 'docTableRow',
                content: [
                  {
                    type: 'docTableCell',
                    content: [
                      { type: 'docNestedTable', attrs: { model } },
                      { type: 'docParagraph' },
                    ],
                  },
                ],
              },
            ],
          },
        ],
      },
    })
    const dom = editor.view.dom
    const gaps = () =>
      Array.from(dom.querySelectorAll<HTMLElement>('.doc-nested-table tr.page-gap'))
    const rows = () =>
      Array.from(dom.querySelectorAll<HTMLTableRowElement>('.doc-nested-table tr:not(.page-gap)'))
    const spec = () => [
      { nestedRow: rows()[1], kind: 'table' as const, cols: 2, page: 1, metrics: m },
    ]
    return { editor, gaps, rows, spec }
  }

  it('adds one gap row, keeps it on the next pass and removes it with the gaps', () => {
    const { editor, gaps, rows, spec } = open()
    setPageGaps(editor.view, spec())
    const [gap] = gaps()
    expect(gap.nextElementSibling).toBe(rows()[1])
    expect((gap.firstElementChild as HTMLTableCellElement).colSpan).toBe(2)
    expect(gap.classList.contains('page-gap-inline')).toBe(true) // left out of the measured flow
    setPageGaps(editor.view, spec())
    expect(gaps()).toEqual([gap])
    setPageGaps(editor.view, [])
    expect(gaps()).toEqual([])
  })

  it('is a page turn with a height, unlike the dashed marker', () => {
    const { spec } = open()
    expect(gapLedgerOf(spec(), [])).toMatchObject([
      { page: 1, kind: 'table', heightPx: 96 + GAP_BAND + 96 },
    ])
  })

  it('writes text typed below the gap into its own cell', () => {
    const { editor, rows, spec } = open()
    setPageGaps(editor.view, spec())
    const td = rows()[1].cells[1]
    td.textContent = 'typed'
    td.dispatchEvent(new Event('input', { bubbles: true }))
    window.dispatchEvent(new Event('ai-docs-commit-tables'))
    let saved: string[][] = []
    editor.state.doc.descendants((node) => {
      if (node.type.name === 'docNestedTable')
        saved = (node.attrs.model as TableModel).rows.map((r) => r.map((c) => c.paras.join('\n')))
    })
    expect(saved).toEqual([
      ['r0c0', 'r0c1'],
      ['r1c0', 'typed'],
      ['r2c0', 'r2c1'],
    ])
  })
})
