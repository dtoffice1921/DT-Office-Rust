import { FIELD_SHELL } from './inline-sdt'
import {
  attrsOf,
  childrenOf,
  escapeXmlText,
  findChild,
  nameOf,
  serializeXNode,
  textOf,
  type XNode,
} from './xml-utils'

/** Drawings pair a modern shape with a legacy twin; they are read elsewhere. */
const DRAWINGS = new Set(['w:drawing', 'w:pict', 'w:object'])
const RUN_TEXT = new Set([
  'w:t',
  'w:delText',
  'w:tab',
  'w:ptab',
  'w:br',
  'w:cr',
  'w:noBreakHyphen',
  'w:softHyphen',
  'w:sym',
])
const PARAGRAPH_CONTENT = new Set(['w:r', 'w:hyperlink', 'w:ins', 'w:del', 'w:sdt', 'm:oMath'])

const holds = (node: XNode, names: ReadonlySet<string>): boolean =>
  childrenOf(node).some((child) => names.has(nameOf(child) ?? '') || holds(child, names))

/** The branch of an mc:AlternateContent whose content the editor can read, if any. */
function readableBranch(node: XNode, wanted: ReadonlySet<string>): XNode[] {
  if (holds(node, DRAWINGS)) return []
  const branches = childrenOf(node).filter((child) =>
    ['mc:Choice', 'mc:Fallback'].includes(nameOf(child) ?? ''),
  )
  const branch = branches.find((candidate) =>
    childrenOf(candidate).some((child) => wanted.has(nameOf(child) ?? '')),
  )
  return branch ? childrenOf(branch) : []
}

/**
 * What a run holds. Word writes an emoji as a choice between its own symbol
 * element, which only Word knows, and the character itself.
 */
export function runChildrenOf(run: XNode): XNode[] {
  const children = childrenOf(run)
  if (!children.some((child) => nameOf(child) === 'mc:AlternateContent')) return children
  return children.flatMap((child) =>
    nameOf(child) === 'mc:AlternateContent' ? readableBranch(child, RUN_TEXT) : [child],
  )
}

/** The same choice around whole runs of a paragraph. */
export function alternateRunsOf(node: XNode): XNode[] {
  return readableBranch(node, PARAGRAPH_CONTENT)
}

/** Blocks of the first Word versions that show the date or page, as the fields they became. */
const FIELD_BLOCKS: Record<string, [instruction: string, format?: Intl.DateTimeFormatOptions]> = {
  'w:pgNum': [' PAGE '],
  'w:dayShort': [' DATE \\@ "dd" ', { day: '2-digit' }],
  'w:dayLong': [' DATE \\@ "dddd" ', { weekday: 'long' }],
  'w:monthShort': [' DATE \\@ "MM" ', { month: '2-digit' }],
  'w:monthLong': [' DATE \\@ "MMMM" ', { month: 'long' }],
  'w:yearShort': [' DATE \\@ "yy" ', { year: '2-digit' }],
  'w:yearLong': [' DATE \\@ "yyyy" ', { year: 'numeric' }],
}

/** A run with such a block, cut into runs and fields; null when it has none. */
export function fieldBlockRuns(run: XNode): XNode[] | null {
  const children = childrenOf(run)
  if (!children.some((child) => (nameOf(child) ?? '') in FIELD_BLOCKS)) return null
  const rPr = children.filter((child) => nameOf(child) === 'w:rPr')
  const out: XNode[] = []
  let plain: XNode[] = []
  const flush = (): void => {
    if (plain.length > 0) out.push({ 'w:r': [...rPr, ...plain] } as unknown as XNode)
    plain = []
  }
  for (const child of children) {
    const block = FIELD_BLOCKS[nameOf(child) ?? '']
    if (!block) {
      if (nameOf(child) !== 'w:rPr') plain.push(child)
      continue
    }
    flush()
    const [instruction, format] = block
    const shown = format ? new Intl.DateTimeFormat(undefined, format).format(new Date()) : '1'
    out.push({
      'w:fldSimple': [{ 'w:r': [...rPr, { 'w:t': [{ '#text': shown }] }] }],
      ':@': { 'w:instr': instruction },
    } as unknown as XNode)
  }
  flush()
  return out
}

/** Elements that only wrap runs: the text shows as it is, the wrapper is kept for the save. */
export const INLINE_WRAPPERS: ReadonlySet<string> = new Set([
  'w:smartTag',
  'w:customXml',
  'w:dir',
  'w:bdo',
])

const ALTERNATE =
  /<mc:AlternateContent\b[^>]*>((?:(?!<mc:AlternateContent\b)[\s\S])*?)<\/mc:AlternateContent>/g

/**
 * XML text without the legacy twins of its drawings, for readers that work on
 * the source. A choice about text keeps the branch that has the text.
 */
export function withoutFallbacks(xml: string): string {
  if (!xml.includes('<mc:Fallback')) return xml
  return xml
    .replace(ALTERNATE, (whole: string, inner: string) => {
      if (/<w:(?:drawing|pict|object)\b/.test(inner)) return whole
      const choice = /<mc:Choice\b[^>]*>([\s\S]*?)<\/mc:Choice>/.exec(inner)?.[1] ?? ''
      if (/<w:t[\s>]/.test(choice)) return choice
      return /<mc:Fallback\b[^>]*>([\s\S]*?)<\/mc:Fallback>/.exec(inner)?.[1] ?? choice
    })
    .replace(/<mc:Fallback[^>]*>[\s\S]*?<\/mc:Fallback>/g, '')
}

/** The runs of a field that shows nothing. */
export function hiddenFieldXml(instruction: string): string {
  return (
    '<w:r><w:fldChar w:fldCharType="begin"/></w:r>' +
    `<w:r><w:instrText xml:space="preserve">${escapeXmlText(instruction)}</w:instrText></w:r>` +
    '<w:r><w:fldChar w:fldCharType="end"/></w:r>'
  )
}

/** The kind of a field marker that has its run to itself. */
function fieldMarker(node: XNode): string | null {
  if (nameOf(node) !== 'w:r') return null
  const marker = findChild(node, 'w:fldChar')
  if (!marker) return null
  const alone = childrenOf(node).every((c) => ['w:rPr', 'w:fldChar'].includes(nameOf(c) ?? ''))
  return alone ? String(attrsOf(marker)['w:fldCharType'] ?? '') : 'shared'
}

const SHOWS = new Set([
  ...DRAWINGS,
  'w:sym',
  'w:tab',
  'w:ptab',
  'w:br',
  'w:cr',
  'w:ruby',
  'm:oMath',
])
const showsSomething = (node: XNode): boolean => textOf(node) !== '' || holds(node, SHOWS)

/**
 * Puts each field that `keepWhole` names (the run model cannot hold it) into an
 * element that has the runs that open and close it as attributes. Its result is read as usual, and the save writes
 * the runs back around it.
 */
export function shellFields(
  nodes: XNode[],
  keepWhole: (field: { instruction: string; nested: boolean; shows: boolean }) => boolean,
): XNode[] {
  if (!nodes.some((node) => fieldMarker(node) === 'begin')) return nodes
  const out: XNode[] = []
  for (let i = 0; i < nodes.length; i++) {
    const field = fieldMarker(nodes[i]!) === 'begin' ? fieldFrom(nodes, i) : null
    const shows = field?.result.some(showsSomething) ?? false
    if (!field || !keepWhole({ ...field, shows })) {
      const last = field ? field.end : i
      out.push(...nodes.slice(i, last + 1))
      i = last
      continue
    }
    const xml = (part: XNode[]): string => part.map(serializeXNode).join('')
    out.push({
      [FIELD_SHELL]: shows ? field.result : [],
      ':@': {
        open: xml(shows ? field.opening : nodes.slice(i, field.end + 1)),
        close: shows ? serializeXNode(nodes[field.end]!) : '',
      },
    } as unknown as XNode)
    i = field.end
  }
  return out
}

/** The field that begins at `start`; null when it does not end among its siblings. */
function fieldFrom(nodes: XNode[], start: number) {
  let depth = 0
  let separate = -1
  let nested = false
  let instruction = ''
  for (let i = start; i < nodes.length; i++) {
    const kind = fieldMarker(nodes[i]!)
    if (kind === 'shared') return null
    if (kind === 'begin' && ++depth > 1) nested = true
    if (kind === 'separate' && depth === 1) separate = i
    if (kind === null && depth === 1 && separate < 0) {
      const code = findChild(nodes[i]!, 'w:instrText')
      if (code) instruction += textOf(code)
    }
    if (kind === 'end' && --depth === 0)
      return {
        end: i,
        nested,
        instruction,
        opening: nodes.slice(start, separate + 1),
        result: separate < 0 ? [] : nodes.slice(separate + 1, i),
      }
  }
  return null
}
