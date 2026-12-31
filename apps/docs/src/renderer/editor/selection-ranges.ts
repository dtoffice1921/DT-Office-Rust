import type { Node as PmNode } from '@tiptap/pm/model'
import type { Selection } from '@tiptap/pm/state'

/** a stretch of the document, in absolute positions */
export interface TextRange {
  from: number
  to: number
}

/**
 * Everything a selection covers, in document order. Commands must walk these
 * and not `selection.from`/`to`: with several table cells selected those two
 * describe a single cell (the one the drag ended in), so a command built on
 * them changes one cell and leaves the other highlighted ones alone.
 */
export function selectionRanges(selection: Selection): TextRange[] {
  return selection.ranges
    .map((range) => ({ from: range.$from.pos, to: range.$to.pos }))
    .sort((a, b) => a.from - b.from)
}

/** `nodesBetween` over every selected range; containers holding several ranges are visited once per range */
export function nodesInSelection(
  doc: PmNode,
  selection: Selection,
  visit: (node: PmNode, pos: number, parent: PmNode | null) => boolean | void,
): void {
  for (const { from, to } of selectionRanges(selection)) doc.nodesBetween(from, to, visit)
}

/** the selected text: ranges (table cells) are joined with `separator`, like the blocks inside them */
export function selectionTextBetween(
  doc: PmNode,
  selection: Selection,
  separator: string,
  leafText?: string | ((leaf: PmNode) => string),
): string {
  return selectionRanges(selection)
    .map(({ from, to }) => doc.textBetween(from, to, separator, leafText))
    .join(separator)
}
