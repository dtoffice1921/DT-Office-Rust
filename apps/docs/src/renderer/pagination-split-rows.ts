/**
 * Page gaps inside a multi-cell table row. Each cell goes on at its own line
 * (planRowSplit), so every cell that does gets a gap of its own; the gaps stand
 * at the same height and one of them, the host, paints the band across the page.
 * Anchors are resolved in the measuring-natural state, where gaps take no space.
 */
import { unshiftRunRect } from './pagination-measure'
import {
  cellBlocks,
  insideVerticalMerge,
  lineStartCharOffset,
  type LineAnchor,
} from './pagination-lines'
import type { RowTurnPatch } from './pagination-types'

export interface SplitCellGap {
  /** in front of a cell child (a block of its own) or at a line start inside one */
  anchor: LineAnchor
  /** the anchor is a line inside a formula, which is one position of the document:
   *  the gap goes in front of that element by DOM */
  inFormula?: true
  ownBlock: boolean
  /** space above the gap: down to the page's text bottom */
  padPx: number
  /** space below it (negative: pulls the next block up over its own margin) */
  afterPx: number
  /** left and right edges (screen px) the gap stands between: the band bleeds from them */
  left: number
  right: number
}

export interface SplitRow {
  tr: HTMLTableRowElement
  heightPx: number
  /** per page turn: the flow y of the new page and the gap of every cell going on */
  turns: Array<{ from: number; cells: SplitCellGap[] }>
  leads: RowTurnPatch['leads']
}

const OBJECTS = 'img, svg, canvas'
const WIDGETS = '.page-gap, .page-float-host'

/** outermost uneditable element of the cell around `el` (a formula, a field, a picture) */
function atomOf(el: Element, cell: Element): Element | null {
  let atom: Element | null = null
  for (let up: Element | null = el; up && up !== cell; up = up.parentElement)
    if (up.getAttribute('contenteditable') === 'false') atom = up
  return atom
}

/** start of the cell line whose ink lies in `band` (screen px): its first text or
 *  object in document order. An uneditable atom is addressed as a whole, except a
 *  formula that began on an earlier line: there the line opens at one of KaTeX's unbreakable pieces */
function lineStartIn(
  cell: Element,
  band: [number, number],
  zoomFactor: number,
): Pick<SplitCellGap, 'anchor' | 'inFormula'> | null {
  const range = document.createRange()
  const inBand = (r: DOMRect) => {
    const mid = (r.top + r.bottom) / 2
    return r.width > 0 && r.height > 0 && mid > band[0] && mid < band[1]
  }
  let begun: Element | null = null
  const walker = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT)
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const el = n instanceof Element ? n : n.parentElement
    if (!el || el.closest(WIDGETS)) continue
    if (n instanceof Element && !n.matches(OBJECTS)) continue
    range.selectNodeContents(n)
    const rects =
      n instanceof Element
        ? [n.getBoundingClientRect()]
        : Array.from(range.getClientRects(), (r) => unshiftRunRect(r, n!, zoomFactor))
    const hit = rects.find(inBand)
    const atom = atomOf(el, cell)
    if (!hit) {
      if (rects.some((r) => r.width > 0 && r.height > 0)) begun = atom
      continue
    }
    // rows of a nested table are not positions of the document
    if (el.closest('.doc-nested-table, .doc-cell-boxes')) return null
    if (atom && atom === begun) {
      const base = el.closest('.katex-base, .katex .base')
      return base ? { anchor: { node: base, charOffset: 0 }, inFormula: true } : null
    }
    if (atom || n instanceof Element) return { anchor: { node: atom ?? el, charOffset: 0 } }
    const node = n as Text
    return { anchor: { node, charOffset: lineStartCharOffset(node, hit.top, zoomFactor) } }
  }
  return null
}

const px = (v: string) => parseFloat(v) || 0

/**
 * Where the gaps of a split row go; null when one of them has no place (inside a
 * nested table, in a vertical merge): such a row keeps the dashed marker.
 * `rowTop` is the row's measured top on screen.
 */
export function resolveSplitRow(
  tr: HTMLTableRowElement,
  patch: RowTurnPatch,
  rowTop: number,
  zoomFactor: number,
): SplitRow | null {
  if (insideVerticalMerge(tr)) return null
  const cells = Array.from(tr.cells)
  const seen = new Map<number, number>()
  const turns: SplitRow['turns'] = []
  for (const turn of patch.turns) {
    const gaps: SplitCellGap[] = []
    for (const cut of turn.cuts) {
      // the cell starts on this page: its lead carries it down
      if (cut.line === 0) continue
      // the same line pushed over two pages in a row
      if (seen.get(cut.cell) === cut.line) return null
      seen.set(cut.cell, cut.line)
      const cell = cells[cut.cell]
      if (!cell) return null
      const blocks = cellBlocks(cell)
      const screenY = (y: number) => rowTop + (y + cut.alignDy) * zoomFactor
      const cellY = (sy: number) => (sy - rowTop) / zoomFactor - cut.alignDy
      if (cut.opensChild) {
        const child = blocks[cut.child]
        const above = blocks[cut.child - 1]
        if (!child || !above) return null
        const flowTop =
          cellY(above.getBoundingClientRect().bottom) + px(getComputedStyle(above).marginBottom)
        const childTop = cellY(child.getBoundingClientRect().top)
        gaps.push({
          anchor: { node: child, charOffset: 0 },
          ownBlock: true,
          padPx: Math.max(0, turn.y - cut.dyPrev - flowTop),
          afterPx: childTop + cut.dy - turn.y - px(getComputedStyle(child).marginTop),
          ...contentEdges(cell, zoomFactor),
        })
        continue
      }
      const start = lineStartIn(cell, [screenY(cut.band[0]), screenY(cut.band[1])], zoomFactor)
      const container = start?.anchor.node.parentElement?.closest(
        'p, h1, h2, h3, h4, h5, h6, .doc-li',
      )
      if (!start || !container || !cell.contains(container)) return null
      gaps.push({
        ...start,
        ownBlock: false,
        padPx: Math.max(0, turn.y - cut.dyPrev - cut.top),
        afterPx: 0,
        ...contentEdges(container, zoomFactor),
        // a formula is a box of its own inside the line
        ...(start.inFormula
          ? { left: (start.anchor.node as Element).getBoundingClientRect().left }
          : {}),
      })
    }
    if (gaps.length === 0) return null
    turns.push({ from: turn.from, cells: gaps })
  }
  return { tr, heightPx: patch.heightPx, turns, leads: patch.leads }
}

/** left and right edges (screen px) of an element's content box */
function contentEdges(el: Element, zoomFactor: number): { left: number; right: number } {
  const r = el.getBoundingClientRect()
  const cs = getComputedStyle(el)
  // a collapsed cell owns half of its declared border: clientLeft is the used width
  const bl = el.clientLeft
  const br = (el as HTMLElement).offsetWidth - el.clientWidth - bl
  return {
    left: r.left + (bl + px(cs.paddingLeft)) * zoomFactor,
    right: r.right - (br + px(cs.paddingRight)) * zoomFactor,
  }
}
