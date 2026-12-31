import type { InlineSdt, Run } from './types'
import { attrsOf, findChild, nameOf, serializeXNode, type XNode } from './xml-utils'

/**
 * The key of an inline control: its own w:id, so a save and a new parse give the
 * same one. A paragraph with controls that share an id, or have none, counts them.
 */
export function inlineSdtKey(sdt: XNode, taken: Set<string>): string {
  const sdtPr = findChild(sdt, 'w:sdtPr')
  const idEl = sdtPr ? findChild(sdtPr, 'w:id') : undefined
  const id = idEl ? String(attrsOf(idEl)['w:val'] ?? '') : ''
  let key = id
  for (let n = 2; key === '' || taken.has(key); n++) key = `${id}#${n}`
  taken.add(key)
  return key
}

/** w:sdtPr and w:sdtEndPr of a control, '' when it has no properties to keep */
export function inlineSdtHead(sdt: XNode): string {
  const sdtPr = findChild(sdt, 'w:sdtPr')
  if (!sdtPr) return ''
  const endPr = findChild(sdt, 'w:sdtEndPr')
  return serializeXNode(sdtPr) + (endPr ? serializeXNode(endPr) : '')
}

/** A field with fields inside it, as `renderField` hands it to the paragraph reader. */
export const FIELD_SHELL = 'dt:field'

/** The shell of a w:smartTag, w:customXml, w:dir or w:bdo, or of a field. */
export function inlineWrapper(node: XNode, taken: Set<string>): Omit<InlineSdt, 'text'> {
  const name = nameOf(node)!
  let key = name
  for (let n = 2; taken.has(key); n++) key = `${name}#${n}`
  taken.add(key)
  if (name === FIELD_SHELL) {
    const { open, close } = attrsOf(node)
    return { key, open, close, head: '' }
  }
  const properties = findChild(node, `${name}Pr`)
  return {
    key,
    open: serializeXNode({ [name]: [], ':@': attrsOf(node) }).replace(/\/>$/, '>'),
    head: properties ? serializeXNode(properties) : '',
  }
}

/** Two paragraphs number their wrappers alike, so a joined paragraph also compares the text. */
export function sameInlineSdt(a: InlineSdt, b: InlineSdt): boolean {
  return a.key === b.key && a.open === b.open && a.text === b.text
}

export function inlineSdtOpen(control: InlineSdt, head: string): string {
  return control.open ? control.open + head : `<w:sdt>${head}<w:sdtContent>`
}

export function inlineSdtClose(control: InlineSdt): string {
  if (control.close) return control.close
  const name = control.open && /^<([^\s>]+)/.exec(control.open)?.[1]
  return name ? `</${name}>` : '</w:sdtContent></w:sdt>'
}

export function sameInlineSdts(a: InlineSdt[] | undefined, b: InlineSdt[] | undefined): boolean {
  if (a === b) return true
  if ((a?.length ?? 0) !== (b?.length ?? 0)) return false
  return !a || a.every((control, i) => sameInlineSdt(control, b![i]))
}

const PLACEHOLDER_STATE = /<w:showingPlcHdr(?:\s[^>]*)?\/>/g
const DATA_BINDING = /<(w|w15):dataBinding(?:\s[^>]*)?\/>/g

/**
 * The head to write for the control at `depth` that opens at run `at`. With new
 * text in the control, Word would still treat it as a placeholder (one click
 * selects it all) and would replace a bound control's text with the stored
 * value, so both marks go.
 */
export function inlineSdtHeadFor(runs: Run[], at: number, depth: number): string {
  const control = runs[at].inlineSdts![depth]
  const isIn = (run: Run): boolean => {
    const other = run.inlineSdts?.[depth]
    return other !== undefined && sameInlineSdt(other, control)
  }
  let text = ''
  for (let i = at; i < runs.length && isIn(runs[i]); i++) text += runs[i].text
  if (text === control.text) return control.head
  return control.head.replace(PLACEHOLDER_STATE, '').replace(DATA_BINDING, '')
}
