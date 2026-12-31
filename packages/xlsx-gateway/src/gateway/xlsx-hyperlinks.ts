/// Surgical hyperlink editing for a worksheet part and its .rels sibling.
/// External targets live as TargetMode="External" relationships referenced by
/// r:id; internal anchors use the `location` attribute and need no rel.

import { nextFreeRelationshipIds } from './xlsx-sheets'

export { ensureRelationshipNamespace } from './xlsx-namespace'

export class HyperlinkEditError extends Error {}

export interface HyperlinkEdit {
  readonly row: number
  readonly column: number
  /// '#Sheet!A1' = internal anchor (leading '#' stripped into `location`);
  /// anything else = external URL; null removes the link.
  readonly target: string | null
}

export interface HyperlinkPatch {
  readonly worksheetXml: string
  /// null when the sheet had no rels file and still needs none.
  readonly relsXml: string | null
  readonly relsChanged: boolean
}

const HYPERLINK_REL_TYPE =
  'http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink'
const EMPTY_RELS =
  '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
  '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' +
  '</Relationships>'

const HYPERLINK_ELEMENT = /<hyperlink\b[^>]*?\bref="([^"]*)"[^>]*\/>/g

/// All edits go through in one pass over each part: a pasted column of links is
/// thousands of edits, and the parts can be megabytes long.
export function applyHyperlinkEdits(
  worksheetXml: string,
  relsXml: string | null,
  edits: readonly HyperlinkEdit[],
): HyperlinkPatch {
  // one link per cell, the last edit of a cell wins
  const targets = new Map(edits.map((edit) => [toA1(edit.row, edit.column), edit.target]))
  const freed = new Set<string>()
  let xml = worksheetXml.replace(HYPERLINK_ELEMENT, (element, ref: string) => {
    if (!targets.has(ref)) return element
    const relId = /\br:id="([^"]+)"/.exec(element)?.[1]
    if (relId !== undefined) freed.add(relId)
    return ''
  })
  for (const kept of xml.matchAll(/<hyperlink\b[^>]*?\br:id="([^"]+)"/g)) freed.delete(kept[1]!)

  let rels = relsXml
  if (rels !== null && freed.size > 0) {
    // Quote-agnostic like the id scan in xlsx-sheets.ts
    rels = rels.replace(/<Relationship\b[^>]*\bId=(["'])([^"']*)\1[^>]*\/>/g, (element, _q, id) =>
      freed.has(id as string) ? '' : element,
    )
  }

  const external = [...targets.values()].filter((target) => target && !target.startsWith('#'))
  const relIds =
    external.length > 0 ? nextFreeRelationshipIds(rels ?? EMPTY_RELS, external.length) : []
  let elements = ''
  let relElements = ''
  let used = 0
  for (const [ref, target] of targets) {
    if (!target) continue
    if (target.startsWith('#')) {
      elements += `<hyperlink ref="${ref}" location="${escapeXmlAttribute(target.slice(1))}"/>`
      continue
    }
    const relId = relIds[used++]!
    elements += `<hyperlink ref="${ref}" r:id="${relId}"/>`
    relElements +=
      `<Relationship Id="${relId}" Type="${HYPERLINK_REL_TYPE}" ` +
      `Target="${escapeXmlAttribute(target)}" TargetMode="External"/>`
  }
  if (elements !== '') xml = insertHyperlinkElement(xml, elements)
  if (relElements !== '') rels = insertRelationships(rels ?? EMPTY_RELS, relElements)

  // An emptied section must go — Excel repairs `<hyperlinks/>` with no children.
  xml = xml.replace(/<hyperlinks>\s*<\/hyperlinks>/, '')
  return { worksheetXml: xml, relsXml: rels, relsChanged: rels !== relsXml }
}

function insertRelationships(relsXml: string, elements: string): string {
  if (relsXml.includes('</Relationships>')) {
    return relsXml.replace('</Relationships>', () => `${elements}</Relationships>`)
  }
  return relsXml.replace(
    /<Relationships\b([^>]*)\/>/,
    (_root, attributes: string) => `<Relationships${attributes}>${elements}</Relationships>`,
  )
}

function insertHyperlinkElement(xml: string, element: string): string {
  if (xml.includes('</hyperlinks>')) {
    return xml.replace('</hyperlinks>', () => `${element}</hyperlinks>`)
  }
  const section = `<hyperlinks>${element}</hyperlinks>`
  // Schema order: hyperlinks follows dataValidations / conditionalFormatting /
  // mergeCells / sheetData and precedes print-related elements and drawings.
  const anchor =
    /<printOptions\b|<pageMargins\b|<pageSetup\b|<headerFooter\b|<rowBreaks\b|<colBreaks\b|<drawing\b|<legacyDrawing\b|<picture\b|<oleObjects\b|<tableParts\b|<extLst\b/.exec(
      xml,
    )
  if (anchor) {
    return xml.slice(0, anchor.index) + section + xml.slice(anchor.index)
  }
  const end = xml.lastIndexOf('</worksheet>')
  if (end === -1) throw new HyperlinkEditError('Worksheet has no closing element.')
  return xml.slice(0, end) + section + xml.slice(end)
}

function toA1(row: number, column: number): string {
  let letters = ''
  let remaining = column + 1
  while (remaining > 0) {
    remaining -= 1
    letters = String.fromCharCode(65 + (remaining % 26)) + letters
    remaining = Math.floor(remaining / 26)
  }
  return `${letters}${row + 1}`
}

function escapeXmlAttribute(input: string): string {
  return input
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
}
