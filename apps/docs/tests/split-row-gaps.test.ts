import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { Editor } from '@tiptap/core'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { gapLedgerOf, GAP_BAND, setPageGaps } from '../src/renderer/editor/pagination-gaps'
import {
  planRowSplit,
  resolveSplitRow,
  settleSplitExtra,
  type SplitRow,
} from '../src/renderer/pagination'
import type {
  RowCellBox,
  RowTurnCut,
  RowTurnPatch,
  TableRowBox,
} from '../src/renderer/pagination-types'

/** A page that ends inside a row whose cells go on turns with a gap in each of them. */

const m = { marginTop: 96, marginBottom: 96, marginLeft: 90, marginRight: 90 }
let editor: Editor | undefined
afterEach(() => {
  editor?.destroy()
  editor = undefined
})

/** a cell of one-line paragraphs, or of one paragraph (`single`), 20px a line */
const cellOf = (lines: number, single = false, more: Partial<RowCellBox> = {}): RowCellBox => ({
  lines: Array.from({ length: lines }, (_, i) => [i * 20, i * 20 + 20]),
  childOf: Array.from({ length: lines }, (_, i) => (single ? 0 : i)),
  paraOf: Array.from({ length: lines }, (_, i) => (single ? 0 : i)),
  childBox: single
    ? [[0, lines * 20]]
    : Array.from({ length: lines }, (_, i) => [i * 20, i * 20 + 20]),
  alignDy: 0,
  alignFrac: 0,
  ...more,
})

const plan = (row: TableRowBox, first: number, page: number) => {
  const canvas: Pick<RowTurnPatch, 'turns' | 'leads'> = { turns: [], leads: [] }
  const result = planRowSplit(row, first, page, () => page, true, undefined, canvas)
  return { result, canvas }
}

describe('planRowSplit page turns for the canvas', () => {
  it('gives every cell that goes on its own line, and none to a finished one', () => {
    const row: TableRowBox = {
      height: 200,
      contentBottom: 200,
      cells: [cellOf(10), cellOf(8, true), cellOf(2)],
    }
    const { canvas } = plan(row, 90, 400)
    expect(canvas.turns).toHaveLength(1)
    const [turn] = canvas.turns
    expect(turn.cuts.map((c) => [c.cell, c.line, c.opensChild])).toEqual([
      [0, 4, true],
      [1, 4, false],
    ])
    // both go on at the top of the new page
    for (const cut of turn.cuts) expect(cut.top + cut.dy).toBeCloseTo(turn.y)
    expect(canvas.leads).toEqual([])
  })

  it('carries the shift of one turn into the next', () => {
    const row: TableRowBox = { height: 600, contentBottom: 600, cells: [cellOf(30), cellOf(30)] }
    const { canvas } = plan(row, 90, 210)
    expect(canvas.turns.length).toBeGreaterThan(1)
    canvas.turns
      .slice(1)
      .forEach((turn, i) =>
        turn.cuts.forEach((cut, k) => expect(cut.dyPrev).toBe(canvas.turns[i].cuts[k].dy)),
      )
  })

  it('moves a centered cell to the middle of its first fragment', () => {
    const row: TableRowBox = {
      height: 200,
      contentBottom: 200,
      cells: [cellOf(10), cellOf(1, false, { alignFrac: 0.5 })],
    }
    const { canvas } = plan(row, 100, 400)
    expect(canvas.leads).toHaveLength(1)
    expect(canvas.leads[0]).toMatchObject({ cell: 1, turns: 0 })
    expect(canvas.leads[0].dy).toBeGreaterThan(30)
    expect(canvas.leads[0].dy).toBeLessThan(50)
  })

  it('leaves the plan itself as it is', () => {
    const row: TableRowBox = { height: 200, contentBottom: 200, cells: [cellOf(10), cellOf(8)] }
    expect(plan(row, 90, 400).result).toEqual(planRowSplit(row, 90, 400, () => 400))
  })
})

describe('settleSplitExtra', () => {
  const row = (over: Partial<TableRowBox>): TableRowBox => ({
    height: 612,
    splitExtra: 8,
    contentHeight: 604,
    ...over,
  })
  it('keeps a stamp that still fits, borders and rounding aside', () => {
    const r = row({ contentHeight: 605 })
    settleSplitExtra(r)
    expect(r.splitExtra).toBe(8)
  })
  it('reads the height again when the content grew or shrank', () => {
    const grown = row({ height: 626, contentHeight: 626 })
    settleSplitExtra(grown)
    expect(grown.splitExtra).toBe(0)
    const shrunk = row({ contentHeight: 560 })
    settleSplitExtra(shrunk)
    expect(shrunk.splitExtra).toBe(52)
  })
  it('does not read below the declared height of the row', () => {
    const r = row({ contentHeight: 300, minHPx: 604 })
    settleSplitExtra(r)
    expect(r.splitExtra).toBe(8)
  })
})

describe('resolveSplitRow', () => {
  const PER_LINE = 10
  const own = Object.getOwnPropertyDescriptor(Range.prototype, 'getClientRects')
  const rect = (top: number, bottom: number) =>
    ({ top, bottom, left: 0, right: 50, width: 50, height: bottom - top }) as DOMRect

  // text runs over 20px lines of ten characters, from the y its element is marked with
  beforeAll(() => {
    Range.prototype.getClientRects = function (this: Range) {
      const node = this.startContainer
      const el = node instanceof Element ? node : node.parentElement!
      const y = Number(el.closest<HTMLElement>('[data-y]')!.dataset.y)
      const from = node instanceof Element ? 0 : this.startOffset
      const to = Math.max(node instanceof Element ? PER_LINE : this.endOffset, from + 1)
      const rects: DOMRect[] = []
      for (let l = Math.floor(from / PER_LINE); l * PER_LINE < to; l++)
        rects.push(rect(y + l * 20 + 2, y + l * 20 + 18))
      return rects as unknown as DOMRectList
    }
  })
  afterAll(() => {
    if (own) Object.defineProperty(Range.prototype, 'getClientRects', own)
    else delete (Range.prototype as Partial<Range>).getClientRects
  })

  const rowOf = (cells: string): HTMLTableRowElement => {
    const table = document.createElement('table')
    table.innerHTML = `<tbody><tr>${cells}</tr></tbody>`
    for (const el of table.querySelectorAll<HTMLElement>('[data-y]')) {
      const y = Number(el.dataset.y)
      el.getBoundingClientRect = () =>
        rect(y, y + 20 * Math.ceil(el.textContent!.length / PER_LINE))
    }
    return table.rows[0]
  }
  const cut = (cell: number, line: number, over: Partial<RowTurnCut> = {}): RowTurnCut => ({
    cell,
    line,
    band: [line * 20, line * 20 + 20],
    child: line,
    opensChild: true,
    top: line * 20,
    dyPrev: 0,
    dy: 10,
    alignDy: 0,
    ...over,
  })
  const patch = (...cuts: RowTurnCut[][]): RowTurnPatch => ({
    blockTop: 0,
    row: 0,
    heightPx: 200,
    turns: cuts.map((c, i) => ({ from: 50 * (i + 1), y: 50 * (i + 1), cuts: c })),
    leads: [],
  })
  const paras = '<td><p data-y="0">a</p><p data-y="20">b</p><p data-y="40">c</p></td>'
  const long = `<td><p data-y="0">${'0123456789'.repeat(4)}</p></td>`
  const inLine = (line: number) => cut(1, line, { child: 0, opensChild: false })

  it('puts a gap before a paragraph in one cell and inside a line run in the other', () => {
    const tr = rowOf(paras + long)
    const got = resolveSplitRow(tr, patch([cut(0, 2), inLine(2)]), 0, 1)!
    const [block, line] = got.turns[0].cells
    expect(block).toMatchObject({ ownBlock: true, padPx: 10, afterPx: 0 })
    expect(block.anchor.node).toBe(tr.cells[0].children[2])
    expect(line).toMatchObject({ ownBlock: false, padPx: 10, afterPx: 0 })
    expect(line.anchor).toEqual({ node: tr.cells[1].firstChild!.firstChild, charOffset: 20 })
  })

  it('opens a formula at the piece the page starts with, and refuses one without pieces', () => {
    const math = (body: string) =>
      `<td><p data-y="0"><span contenteditable="false"><span class="katex">${body}</span></span></p></td>`
    const piece = (y: number) => `<span class="katex-base" data-y="${y}">x</span>`
    const split = rowOf(paras + math(piece(0) + piece(20) + piece(40)))
    const got = resolveSplitRow(split, patch([cut(0, 2), inLine(2)]), 0, 1)!
    expect(got.turns[0].cells[1]).toMatchObject({ inFormula: true, padPx: 10 })
    expect(got.turns[0].cells[1].anchor.node).toBe(split.querySelectorAll('.katex-base')[2])
    const field = rowOf(paras + math('<i data-y="0">x</i><i data-y="40">y</i>'))
    expect(resolveSplitRow(field, patch([cut(0, 2), inLine(2)]), 0, 1)).toBeNull()
  })

  it('leaves to the dashed marker what has no place for a gap', () => {
    const merged = rowOf(paras + long)
    merged.cells[0].rowSpan = 2
    expect(resolveSplitRow(merged, patch([cut(0, 2), inLine(2)]), 0, 1)).toBeNull()
    const nested = rowOf(
      `${paras}<td><div class="doc-nested-table"><p data-y="40">inner</p></div></td>`,
    )
    expect(resolveSplitRow(nested, patch([cut(0, 2), inLine(2)]), 0, 1)).toBeNull()
    // one line pushed over two pages in a row
    const twice = rowOf(paras + long)
    expect(resolveSplitRow(twice, patch([cut(0, 2)], [cut(0, 2)]), 0, 1)).toBeNull()
  })
})

describe('gaps drawn in a split row', () => {
  const para = (text: string) => ({ type: 'docParagraph', content: [{ type: 'text', text }] })
  const open = () => {
    const cell = (...texts: string[]) => ({ type: 'docTableCell', content: texts.map(para) })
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
                content: [cell('a1', 'a2'), cell('b1', 'b2'), cell('c1')],
              },
            ],
          },
        ],
      },
    })
    const view = editor.view
    const tr = view.dom.querySelector<HTMLTableRowElement>('tr')!
    // what styles.css gives it; the row height leaves border-spacing out
    tr.closest('table')!.style.borderCollapse = 'collapse'
    const row: SplitRow = { tr, heightPx: 200, turns: [], leads: [{ cell: 2, turns: 1, dy: 5 }] }
    const before = (text: string) => {
      let at = -1
      view.state.doc.descendants((n, pos) => {
        if (n.type.name === 'docParagraph' && n.textContent === text) at = pos
      })
      return at
    }
    const spec = () => [
      {
        kind: 'cell' as const,
        row,
        bandPx: 816,
        page: 1,
        metrics: m,
        cells: [
          { pos: before('a2'), padPx: 12, afterPx: 3, ownBlock: true },
          { pos: before('b2'), padPx: 7, afterPx: -4, ownBlock: true },
        ],
      },
    ]
    const wraps = () => Array.from(view.dom.querySelectorAll<HTMLElement>('.page-split-gap'))
    return { view, tr: () => view.dom.querySelector('tr')!, spec, wraps }
  }

  it('hosts the band in one cell and a blank of the same height in the others', () => {
    const { view, tr, spec, wraps } = open()
    setPageGaps(view, spec())
    const [host, other] = wraps()
    expect(wraps()).toHaveLength(2)
    expect(view.dom.querySelectorAll('.page-gap')).toHaveLength(1)
    expect(host.querySelector<HTMLElement>('.page-gap')!.style.width).toBe('816px')
    expect(host.style.paddingTop).toBe('12px')
    expect(host.style.paddingBottom).toBe('3px')
    const height = 96 + GAP_BAND + 96
    expect((other.firstElementChild as HTMLElement).style.height).toBe(`${height}px`)
    expect(other.style.marginBottom).toBe('-4px')
    expect(host.nextElementSibling!.textContent).toBe('a2')
    expect(tr().classList.contains('page-split-row')).toBe(true)
    expect(tr().style.getPropertyValue('--split-row-h')).toBe(`${200 + height}px`)
    // a cell that starts below the turn is carried down by the gap too
    expect((tr().children[2] as HTMLElement).style.getPropertyValue('--split-lead')).toBe(
      `${(5 + height).toFixed(2)}px`,
    )
  })

  it('keeps the same elements on the next pass and leaves nothing behind', () => {
    const { view, tr, spec, wraps } = open()
    const doc = view.state.doc
    setPageGaps(view, spec())
    const first = wraps()
    setPageGaps(view, spec())
    expect(wraps()).toEqual(first)
    setPageGaps(view, [])
    expect(wraps()).toEqual([])
    expect(tr().classList.contains('page-split-row')).toBe(false)
    expect(view.state.doc).toBe(doc)
  })

  it('counts as one page turn', () => {
    const { spec } = open()
    expect(gapLedgerOf(spec(), [])).toMatchObject([
      { page: 1, kind: 'cell', heightPx: 96 + GAP_BAND + 96 },
    ])
  })
})
