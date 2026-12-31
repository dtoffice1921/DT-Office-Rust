/**
 * A section ends with the mark of its last paragraph, as in Word. Joining that
 * paragraph to the one above leaves the mark, so the joined paragraph now ends
 * the section. ProseMirror gives it the attributes of its first half; the break
 * is known by the `docxIndex` of the paragraph that holds it, which went with the
 * second, and the section lost its page setup, headers and footers.
 */
import { Extension } from '@tiptap/core'
import type { Node as PmNode } from '@tiptap/pm/model'
import { Plugin, PluginKey, type EditorState, type Transaction } from '@tiptap/pm/state'
import { ReplaceAroundStep } from '@tiptap/pm/transform'
import { formattingMarksPluginKey } from './formatting-marks'
import { TRACK_IGNORE } from './revisions'

interface Block {
  node: PmNode
  pos: number
}

const indexOf = (node: PmNode) => node.attrs.docxIndex as number | null | undefined

/** where the end of a block's text went, or null when its closing mark was deleted */
function movedEnd(block: Block, trs: readonly Transaction[]): number | null {
  let pos = block.pos + block.node.nodeSize - 1
  for (const tr of trs) {
    for (let i = 0; i < tr.steps.length; i++) {
      const result = tr.mapping.maps[i]!.mapResult(pos)
      // a changed attribute or list level writes the same mark again
      if (result.deletedAfter && !(tr.steps[i] instanceof ReplaceAroundStep)) return null
      pos = result.pos
    }
  }
  return pos
}

/** hands the anchor of a section-ending paragraph to the one it was joined to; null when none was */
export function keepSectionBreaks(
  trs: readonly Transaction[],
  before: EditorState,
  state: EditorState,
): Transaction | null {
  const breaks = formattingMarksPluginKey.getState(before)?.meta.breaks
  if (!breaks?.size || !trs.some((tr) => tr.docChanged)) return null
  const live = new Set<number>()
  state.doc.forEach((node) => {
    const idx = indexOf(node)
    if (typeof idx === 'number') live.add(idx)
  })
  const old: Block[] = []
  before.doc.forEach((node, pos) => old.push({ node, pos }))
  const tr = state.tr
  for (let i = 0; i < old.length; i++) {
    const idx = indexOf(old[i]!.node)
    if (typeof idx !== 'number' || !breaks.has(idx) || live.has(idx)) continue
    live.add(idx)
    if (!old[i]!.node.isTextblock) continue
    // what was split off below it and not saved yet is still in the section
    while (i + 1 < old.length && (indexOf(old[i + 1]!.node) ?? idx) === idx) i++
    const { node } = old[i]!
    const end = movedEnd(old[i]!, trs)
    const $end = end === null ? null : state.doc.resolve(end)
    if (!$end || $end.depth === 0) continue
    const joined = $end.node(1)
    // a content control is written around its own paragraphs
    if (!joined.isTextblock || joined.attrs.sdtShell || node.attrs.sdtShell) continue
    const pos = $end.before(1)
    tr.setNodeAttribute(pos, 'docxIndex', idx)
    // a tracked change of the page setup is recorded in the break
    const change = (node.attrs.sectPrChange as string | null | undefined) ?? null
    if ((joined.attrs.sectPrChange ?? null) !== change)
      tr.setNodeAttribute(pos, 'sectPrChange', change)
  }
  if (!tr.docChanged) return null
  if (state.storedMarks) tr.setStoredMarks(state.storedMarks)
  return tr.setMeta(TRACK_IGNORE, true)
}

export const SectionBreakKeep = Extension.create({
  name: 'sectionBreakKeep',
  addProseMirrorPlugins() {
    return [
      new Plugin({ key: new PluginKey('sectionBreakKeep'), appendTransaction: keepSectionBreaks }),
    ]
  },
})
