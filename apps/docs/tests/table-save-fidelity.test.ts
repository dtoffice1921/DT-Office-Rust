import { Editor } from '@tiptap/core'
import type { Node as ProseNode } from '@tiptap/pm/model'
import { CellSelection, deleteColumn } from '@tiptap/pm/tables'
import JSZip from 'jszip'
import { afterEach, describe, expect, it } from 'vitest'
import { parseDocx, saveDocx, type ParsedDocFull } from '@dtoffice/docx-engine'
import { buildDocx } from '../../../packages/docx-engine/tests/helpers/build-docx'
import { blocksToPmDoc, pmDocToSavePlan } from '../src/renderer/editor/convert'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { insertRowsOrColumns, mergeTableCells } from '../src/renderer/editor/table-ops'

/**
 * Any formatting or structure edit writes the whole table again. These tests
 * hold that to what the user changed: every other cell keeps its bytes, and the
 * edited cell keeps what the editor does not model.
 */

/** one cell per kind of content; saving an edit elsewhere must not touch any of them */
const CELLS: Record<string, string> = {
  pStyle: '<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  outline: '<w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  link: '<w:p><w:hyperlink r:id="rIdL"><w:r><w:t>x</w:t></w:r></w:hyperlink></w:p>',
  anchor: '<w:p><w:hyperlink w:anchor="bm1"><w:r><w:t>x</w:t></w:r></w:hyperlink></w:p>',
  bookmark:
    '<w:p><w:bookmarkStart w:id="3" w:name="bm1"/><w:r><w:t>x</w:t></w:r><w:bookmarkEnd w:id="3"/></w:p>',
  field:
    '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>',
  simple: '<w:p><w:fldSimple w:instr=" =SUM(ABOVE) "><w:r><w:t>12</w:t></w:r></w:fldSimple></w:p>',
  ref: '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> REF bm1 \\h </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>x</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>',
  math: '<w:p><m:oMath><m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath></w:p>',
  tabs: '<w:p><w:pPr><w:tabs><w:tab w:val="center" w:pos="700"/></w:tabs></w:pPr><w:r><w:t>x</w:t></w:r><w:r><w:tab/><w:t>y</w:t></w:r></w:p>',
  keep: '<w:p><w:pPr><w:keepNext/><w:keepLines/><w:widowControl w:val="0"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  spacing:
    '<w:p><w:pPr><w:spacing w:before="60" w:after="60" w:line="360" w:lineRule="exact"/><w:ind w:left="200" w:hanging="100"/><w:jc w:val="center"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  borders:
    '<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="FF0000"/></w:pBdr><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  num: '<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  run: '<w:p><w:r><w:rPr><w:rStyle w:val="Strong"/><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:smallCaps/><w:color w:val="FF0000"/><w:spacing w:val="20"/><w:sz w:val="30"/><w:highlight w:val="yellow"/><w:u w:val="double"/><w:lang w:val="fr-FR"/></w:rPr><w:t>x</w:t></w:r></w:p>',
  pmark:
    '<w:p><w:pPr><w:rPr><w:b/><w:color w:val="00FF00"/><w:sz w:val="40"/></w:rPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  empty: '<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:rPr><w:sz w:val="40"/></w:rPr></w:pPr></w:p>',
  textAlign:
    '<w:p><w:pPr><w:textAlignment w:val="center"/><w:suppressAutoHyphens/><w:mirrorIndents/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  breaks:
    '<w:p><w:r><w:t>x</w:t><w:br/><w:t>y</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:noBreakHyphen/><w:softHyphen/><w:sym w:font="Wingdings" w:char="F0FC"/></w:r></w:p>',
  sdt: '<w:p><w:sdt><w:sdtPr><w:alias w:val="A"/><w:tag w:val="T"/></w:sdtPr><w:sdtContent><w:r><w:t>x</w:t></w:r></w:sdtContent></w:sdt></w:p>',
  sdtBlock:
    '<w:sdt><w:sdtPr><w:alias w:val="B"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>x</w:t></w:r></w:p></w:sdtContent></w:sdt>',
  ins: '<w:p><w:ins w:id="9" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>x</w:t></w:r></w:ins><w:del w:id="10" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>z</w:delText></w:r></w:del></w:p>',
  footnote:
    '<w:p><w:r><w:t>x</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="2"/></w:r></w:p>',
  shape:
    '<w:p><w:r><w:t>x</w:t></w:r><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>100</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>100</wp:posOffset></wp:positionV><wp:extent cx="900000" cy="300000"/><wp:wrapNone/><wp:docPr id="71" name="Box"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>',
  complexFormula:
    '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> =SUM(LEFT) </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>',
  comment:
    '<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>x</w:t></w:r></w:p><w:p><w:r><w:t>y</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>',
  tracked:
    '<w:p><w:pPr><w:jc w:val="center"/><w:rPr><w:ins w:id="21" w:author="A" w:date="2026-01-01T00:00:00Z"/></w:rPr><w:pPrChange w:id="20" w:author="A" w:date="2026-01-01T00:00:00Z"><w:pPr><w:textAlignment w:val="top"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  chars:
    '<w:p><w:pPr><w:ind w:firstLineChars="200" w:firstLine="420"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
  nested:
    '<w:p/><w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/></w:tblPr><w:tblGrid><w:gridCol w:w="900"/></w:tblGrid><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>n</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>',
}

const LINK_REL =
  '<Relationship Id="rIdL" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://a.b/" TargetMode="External"/>'
const COMMENTS =
  '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">' +
  '<w:comment w:id="1" w:author="A"><w:p><w:r><w:t>note</w:t></w:r></w:p></w:comment></w:comments>'

const editors: Editor[] = []
afterEach(() => editors.splice(0).forEach((e) => e.destroy()))

const rowOf = (...cells: string[]) =>
  `<w:tr>${cells.map((c) => `<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>${c}</w:tc>`).join('')}</w:tr>`
const tableOf = (columns: number, ...rows: string[]) =>
  '<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>' +
  '<w:gridCol w:w="2000"/>'.repeat(columns) +
  `</w:tblGrid>${rows.join('')}</w:tbl><w:p><w:r><w:t>end</w:t></w:r></w:p>`
const text = (value: string) => `<w:p><w:r><w:t>${value}</w:t></w:r></w:p>`

async function open(bodyXml: string): Promise<{ editor: Editor; parsed: ParsedDocFull }> {
  const parsed = await parseDocx(
    await buildDocx({
      bodyXml,
      withNumbering: true,
      extraRels: LINK_REL,
      extraParts: [
        {
          path: 'word/comments.xml',
          xml: COMMENTS,
          contentType:
            'application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml',
        },
      ],
    }),
  )
  return { editor: edit(parsed), parsed }
}

function edit(parsed: ParsedDocFull): Editor {
  const editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: blocksToPmDoc(parsed.blocks) as never,
  })
  editors.push(editor)
  return editor
}

async function save(editor: Editor, parsed: ParsedDocFull) {
  const plan = pmDocToSavePlan(editor.getJSON() as never, parsed.blocks)
  const bytes = await saveDocx(parsed, plan.saveBlocks)
  const zip = await JSZip.loadAsync(bytes)
  const xml = await zip.file('word/document.xml')!.async('string')
  return {
    bytes,
    xml,
    rels: await zip.file('word/_rels/document.xml.rels')!.async('string'),
    cells: cellsOf(xml),
  }
}

/** content of each outer cell, without its w:tcPr */
function cellsOf(xml: string): string[] {
  const out: string[] = []
  let depth = 0
  let start = 0
  for (const m of xml.matchAll(/<(\/?)w:tc(?=[\s>])[^>]*>/g)) {
    if (!m[1]) {
      if (depth++ === 0) start = m.index + m[0].length
    } else if (--depth === 0)
      out.push(xml.slice(start, m.index).replace(/^<w:tcPr>[\s\S]*?<\/w:tcPr>/, ''))
  }
  return out
}

/** position and node of the first text node with this text */
function find(editor: Editor, value: string): { from: number; to: number } {
  let from = -1
  editor.state.doc.descendants((n, pos) => {
    if (from === -1 && n.isText && n.text === value) from = pos
  })
  expect(from, value).toBeGreaterThan(-1)
  return { from, to: from + value.length }
}

const select = (editor: Editor, value: string) =>
  editor.chain().setTextSelection(find(editor, value))

function cellPositions(doc: ProseNode): number[] {
  const out: number[] = []
  doc.descendants((n, pos) => {
    if (n.type.name === 'docTableCell' || n.type.name === 'docTableHeader') out.push(pos)
  })
  return out
}

describe('an edit in one cell leaves every other cell as it was', () => {
  const names = Object.keys(CELLS)
  const body = tableOf(1, rowOf(text('EDIT')), ...names.map((n) => rowOf(CELLS[n]!)))
  const edits: Array<[string, (editor: Editor) => void, number]> = [
    ['formatting', (e) => void select(e, 'EDIT').setMark('bold').run(), 1],
    ['typing', (e) => e.view.dispatch(e.state.tr.insertText('!', find(e, 'EDIT').to)), 1],
    [
      'inserting a row above',
      (e) => {
        select(e, 'EDIT').run()
        insertRowsOrColumns(1, 'above', 600)(e.state, e.view.dispatch)
      },
      2,
    ],
    [
      'inserting a row and formatting',
      (e) => {
        select(e, 'EDIT').setMark('bold').run()
        insertRowsOrColumns(1, 'above', 600)(e.state, e.view.dispatch)
      },
      2,
    ],
  ]
  for (const [what, change, offset] of edits) {
    it(what, async () => {
      const { editor, parsed } = await open(body)
      change(editor)
      const { cells } = await save(editor, parsed)
      expect(cells).toHaveLength(names.length + offset)
      const kept = Object.fromEntries(names.map((n, i) => [n, cells[i + offset]]))
      expect(kept).toEqual(CELLS)
    })
  }

  it('deleting a column', async () => {
    const { editor, parsed } = await open(
      tableOf(2, ...names.map((n, i) => rowOf(text(`c${i}`), CELLS[n]!))),
    )
    select(editor, 'c3').run()
    deleteColumn(editor.state, editor.view.dispatch)
    const { cells } = await save(editor, parsed)
    expect(Object.fromEntries(names.map((n, i) => [n, cells[i]]))).toEqual(CELLS)
  })

  it('and says nothing of a document that was not edited', async () => {
    const { editor, parsed } = await open(body)
    const plan = pmDocToSavePlan(editor.getJSON() as never, parsed.blocks)
    expect(plan.saveBlocks.every((b) => b.kind === 'original')).toBe(true)
  })
})

describe('the edited cell keeps what the editor does not model', () => {
  const bold = async (cell: string, value = 'x') => {
    const { editor, parsed } = await open(tableOf(1, rowOf(cell)))
    select(editor, value).setMark('bold').run()
    const out = await save(editor, parsed)
    expect(out.cells[0]).toContain('<w:b/>')
    return out.cells[0]!
  }

  it('paragraph style, properties and mark formatting', async () => {
    const cell = await bold(
      '<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:textAlignment w:val="center"/><w:outlineLvl w:val="1"/>' +
        '<w:rPr><w:b/><w:color w:val="00FF00"/><w:sz w:val="40"/></w:rPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>',
    )
    expect(cell).toContain(
      '<w:pPr><w:pStyle w:val="Heading1"/><w:textAlignment w:val="center"/><w:outlineLvl w:val="1"/>' +
        '<w:rPr><w:b/><w:color w:val="00FF00"/><w:sz w:val="40"/></w:rPr></w:pPr>',
    )
  })

  it('bookmarks, floating shapes and block content controls', async () => {
    expect(await bold(CELLS.bookmark!)).toMatch(
      /<w:bookmarkStart w:id="3" w:name="bm1"\/>.*<w:t[^>]*>x<\/w:t>.*<w:bookmarkEnd w:id="3"\/>/,
    )
    expect(await bold(CELLS.shape!)).toContain('name="Box"')
    expect(await bold(CELLS.sdtBlock!)).toMatch(
      /^<w:sdt><w:sdtPr><w:alias w:val="B"\/><\/w:sdtPr><w:sdtContent><w:p>.*<\/w:p><\/w:sdtContent><\/w:sdt>$/,
    )
  })

  it('a formula field', async () => {
    expect(await bold(CELLS.complexFormula!, '7')).toContain('> =SUM(LEFT) </w:instrText>')
    expect(await bold(CELLS.simple!, '12')).toContain('> =SUM(ABOVE) </w:instrText>')
  })

  it('the paragraphs next to the edited one, and a nested table', async () => {
    const simple = CELLS.simple!
    const cell = await bold(text('EDIT') + simple + CELLS.nested!, 'EDIT')
    expect(cell.endsWith(simple + CELLS.nested!)).toBe(true)
  })

  it('a new paragraph inside a content control stays inside it', async () => {
    const { editor, parsed } = await open(tableOf(1, rowOf(CELLS.sdtBlock! + CELLS.simple!)))
    editor.commands.setTextSelection(find(editor, 'x').to)
    editor.commands.splitBlock()
    editor.commands.insertContent('new')
    const { cells } = await save(editor, parsed)
    expect(cells[0]).toMatch(/new<\/w:t><\/w:r><\/w:p><\/w:sdtContent><\/w:sdt>/)
    expect(cells[0]!.endsWith(CELLS.simple!)).toBe(true)
  })

  it('an indent in character units, and a flag the user turned off is gone', async () => {
    expect(await bold(CELLS.chars!)).toContain('<w:ind w:firstLineChars="200" w:firstLine="420"/>')
    const { editor, parsed } = await open(tableOf(1, rowOf(CELLS.keep!)))
    select(editor, 'x').updateAttributes('docParagraph', { keepNext: null }).run()
    const { cells } = await save(editor, parsed)
    expect(cells[0]).not.toContain('keepNext')
    expect(cells[0]).toContain('<w:keepLines/><w:widowControl w:val="0"/>')
  })
})

describe('cells the user merged', () => {
  it('keep the floating shapes, nested tables and content of every one of them', async () => {
    const row = rowOf(text('a'), CELLS.shape!, CELLS.nested!, CELLS.math!)
    const { editor, parsed } = await open(tableOf(4, row))
    const cells = cellPositions(editor.state.doc)
    editor.view.dispatch(
      editor.state.tr.setSelection(CellSelection.create(editor.state.doc, cells[0]!, cells[3]!)),
    )
    expect(mergeTableCells(editor.state, editor.view.dispatch)).toBe(true)
    const saved = await save(editor, parsed)
    expect(saved.cells).toHaveLength(1)
    const [merged] = saved.cells
    for (const kept of [CELLS.shape!, CELLS.math!, /<w:tbl>.*<\/w:tbl>/.exec(CELLS.nested!)![0]])
      expect(merged).toContain(kept)
  })
})

describe('what the user adds in a cell is saved', () => {
  const grid = tableOf(2, rowOf(text('a'), text('b')), rowOf(text('c'), text('d')))

  it('a new link gets its relationship', async () => {
    const { editor, parsed } = await open(grid)
    select(editor, 'b').setMark('link', { href: 'https://example.com/?a=1&b=2' }).run()
    const { cells, rels } = await save(editor, parsed)
    const rId = /<w:hyperlink r:id="(rId\d+)"/.exec(cells[1]!)?.[1]
    expect(rels).toMatch(
      new RegExp(`Id="${rId}"[^>]*Target="https://example\\.com/\\?a=1&amp;b=2"`),
    )
  })

  it('so does one in a table that is new', async () => {
    const { editor, parsed } = await open(grid)
    const table = editor.getJSON().content![0]!
    table.attrs = { ...table.attrs, docxIndex: null }
    editor.commands.insertContentAt(editor.state.doc.content.size, table)
    let last = 0
    editor.state.doc.descendants((n, pos) => {
      if (n.isText && n.text === 'd') last = pos
    })
    editor.commands.setTextSelection({ from: last, to: last + 1 })
    editor.commands.setMark('link', { href: 'https://example.com/' })
    const { cells, rels } = await save(editor, parsed)
    expect(cells[7]).toMatch(/<w:hyperlink r:id="rId\d+"/)
    expect(rels).toContain('https://example.com/')
  })

  it('a paragraph style, an outline level and a bookmark', async () => {
    const { editor, parsed } = await open(grid)
    select(editor, 'c')
      .updateAttributes('docParagraph', {
        styleId: 'Heading1',
        outlineLevel: 3,
        bookmarks: ['mine'],
      })
      .run()
    const { bytes, cells } = await save(editor, parsed)
    expect(cells[2]).toMatch(
      /^<w:p><w:pPr><w:pStyle w:val="Heading1"\/><w:outlineLvl w:val="2"\/><\/w:pPr><w:bookmarkStart w:id="\d+" w:name="mine"\/>/,
    )
    const para = (await parseDocx(bytes)).blocks[0]!.table!.rows[1]![0]!.richParas![0]!
    expect(para).toMatchObject({ styleId: 'Heading1', outlineLevel: 3, bookmarks: ['mine'] })
  })

  it('a bookmark that was removed', async () => {
    const { editor, parsed } = await open(tableOf(1, rowOf(CELLS.bookmark!)))
    select(editor, 'x').updateAttributes('docParagraph', { bookmarks: null }).run()
    expect((await save(editor, parsed)).cells[0]).not.toContain('w:bookmark')
  })

  it('tracked changes on a cell paragraph, until they are accepted', async () => {
    const { editor, parsed } = await open(tableOf(1, rowOf(CELLS.tracked!), rowOf(text('y'))))
    const paragraph = () => editor.state.doc.resolve(find(editor, 'x').from).parent
    expect(JSON.parse(paragraph().attrs.pPrChange as string)).toMatchObject({ author: 'A' })
    expect(JSON.parse(paragraph().attrs.paraMarkIns as string)).toMatchObject({ author: 'A' })
    select(editor, 'x')
      .updateAttributes('docParagraph', { pPrChange: null, paraMarkIns: null })
      .run()
    select(editor, 'y')
      .updateAttributes('docParagraph', {
        align: 'right',
        pPrChange: JSON.stringify({ author: 'B', date: '2026-01-02T00:00:00Z', old: {} }),
      })
      .run()
    const { cells } = await save(editor, parsed)
    expect(cells[0]).toMatch(
      /^<w:p><w:pPr><w:jc w:val="center"\/>(<w:rPr\/>|<w:rPr><\/w:rPr>)?<\/w:pPr>/,
    )
    expect(cells[1]).toMatch(/<w:jc w:val="right"\/><w:pPrChange [^>]*w:author="B"/)
  })
})

describe('a comment over several cells', () => {
  it('is one range in the file and comes back over the same cells', async () => {
    const { editor, parsed } = await open(
      tableOf(2, rowOf(text('a'), text('b')), rowOf(text('c'), text('d'))),
    )
    const cells = cellPositions(editor.state.doc)
    const selection = CellSelection.create(editor.state.doc, cells[0]!, cells[3]!)
    const mark = editor.schema.marks.comment!.create({ ids: '1' })
    const tr = editor.state.tr
    for (const range of selection.ranges) tr.addMark(range.$from.pos, range.$to.pos, mark)
    editor.view.dispatch(tr)
    const { bytes, xml } = await save(editor, parsed)
    for (const tag of ['commentRangeStart', 'commentRangeEnd', 'commentReference'])
      expect(xml.match(new RegExp(`<w:${tag} `, 'g')), tag).toHaveLength(1)
    expect(xml.indexOf('commentRangeStart')).toBeLessThan(xml.indexOf('>a<'))
    expect(xml.indexOf('commentRangeEnd')).toBeGreaterThan(xml.indexOf('>d<'))
    expect(xml).not.toMatch(/<w:r><\/w:r>/)

    const again = await parseDocx(bytes)
    const ids = again.blocks[0]!.table!.rows.flat().map((c) => c.richParas![0]!.runs[0]!.commentIds)
    expect(ids).toEqual([['1'], ['1'], ['1'], ['1']])
    expect(again.blocks[1]!.runs![0]!.commentIds).toBeUndefined()

    // editing a cell in the middle keeps it one range
    const second = edit(again)
    select(second, 'b').setMark('bold').run()
    const resaved = await save(second, again)
    for (const tag of ['commentRangeStart', 'commentRangeEnd', 'commentReference'])
      expect(resaved.xml.match(new RegExp(`<w:${tag} `, 'g')), tag).toHaveLength(1)
  })
})

describe('text typed in a cell that holds a table', () => {
  const styled = (value: string, color: string) =>
    `<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:color w:val="${color}"/></w:rPr><w:t>${value}</w:t></w:r></w:p>`
  const inner = tableOf(1, rowOf(styled('in', '00FF00'))).replace(/<w:p><w:r><w:t>end.*$/, '')
  const body = tableOf(
    2,
    rowOf(text('x'), styled('top', 'FF0000') + inner + styled('low', '0000FF')),
  )

  const type = (editor: Editor, before: string) => {
    editor.view.dispatch(editor.state.tr.insertText('new ', find(editor, before).from))
  }
  /** what leaving an edited cell of the nested table commits */
  const typeInNested = (editor: Editor) => {
    editor.state.doc.descendants((node, pos) => {
      if (node.type.name !== 'docNestedTable') return
      const model = structuredClone(node.attrs.model)
      model.rows[0][0].paras = ['new in']
      delete model.rows[0][0].richParas
      editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { model }))
    })
  }

  it('is saved, and the nested table keeps its bytes', async () => {
    for (const word of ['top', 'low']) {
      const { editor, parsed } = await open(body)
      type(editor, word)
      const { cells } = await save(editor, parsed)
      expect(cells[1]).toContain(inner)
      const other = word === 'top' ? styled('low', '0000FF') : styled('top', 'FF0000')
      expect(cells[1]).toContain(other)
      const color = word === 'top' ? 'FF0000' : '0000FF'
      expect(cells[1]).toMatch(new RegExp(`w:val="${color}"/></w:rPr><w:t[^>]*>new ${word}<`))
      expect(cells[1]!.match(/<w:jc w:val="center"\/>/g)).toHaveLength(3)
    }
  })

  it('is saved together with text typed in the nested table', async () => {
    const { editor, parsed } = await open(body)
    type(editor, 'low')
    typeInNested(editor)
    const { cells } = await save(editor, parsed)
    expect(cells[1]).toMatch(/>new low</)
    expect(cells[1]).toMatch(/w:val="00FF00"\/><\/w:rPr><w:t[^>]*>new in</)
    expect(cells[1]).toContain(styled('top', 'FF0000'))
  })

  it('keeps the nested table formatted when the outer table is written again', async () => {
    const { editor, parsed } = await open(body)
    typeInNested(editor)
    select(editor, 'x').setMark('bold').run()
    const { cells } = await save(editor, parsed)
    expect(cells[0]).toContain('<w:b/>')
    expect(cells[1]).toMatch(
      /<w:tblStyle w:val="TableGrid"\/>.*<w:jc w:val="center"\/>.*w:val="00FF00"\/><\/w:rPr><w:t[^>]*>new in</,
    )
  })
})
