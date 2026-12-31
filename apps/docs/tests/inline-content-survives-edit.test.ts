import { Editor } from '@tiptap/core'
import JSZip from 'jszip'
import { afterEach, describe, expect, it } from 'vitest'
import { parseDocx, saveDocx } from '@dtoffice/docx-engine'
import { buildDocx } from '../../../packages/docx-engine/tests/helpers/build-docx'
import { blocksToPmDoc, pmDocToSavePlan } from '../src/renderer/editor/convert'
import { editorExtensions } from '../src/renderer/editor/extensions'

/**
 * Content that shares a paragraph with the text the user edits. What the editor
 * does not model must still be there, once, after typing, formatting or a split.
 */

const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const PNG = Uint8Array.from(
  atob(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  ),
  (c) => c.charCodeAt(0),
)
const text = (value: string) => `<w:r><w:t xml:space="preserve">${value}</w:t></w:r>`
const fieldChar = (type: string) => `<w:r><w:fldChar w:fldCharType="${type}"/></w:r>`
const instr = (code: string) => `<w:r><w:instrText xml:space="preserve">${code}</w:instrText></w:r>`
const page = `${fieldChar('begin')}${instr(' PAGE ')}${fieldChar('separate')}${text('1')}${fieldChar('end')}`
const graphic = (uri: string, xml: string) =>
  `<a:graphic><a:graphicData uri="${uri}">${xml}</a:graphicData></a:graphic>`
const shape = (cy: number) =>
  graphic(
    'http://schemas.microsoft.com/office/word/2010/wordprocessingShape',
    `<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="${cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>`,
  )
const picture = graphic(
  'http://schemas.openxmlformats.org/drawingml/2006/picture',
  '<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="300000" cy="300000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>',
)
const chart = graphic(
  'http://schemas.openxmlformats.org/drawingml/2006/chart',
  '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdChart"/>',
)
const inline = (g: string) =>
  `<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="900000" cy="300000"/><wp:docPr id="7" name="d"/>${g}</wp:inline></w:drawing></w:r>`
const anchor = (g: string, cy = 300000) =>
  `<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>100000</wp:posOffset></wp:positionV><wp:extent cx="900000" cy="${cy}"/><wp:wrapNone/><wp:docPr id="8" name="d"/>${g}</wp:anchor></w:drawing></w:r>`
const vml = (style: string) =>
  `<w:r><w:pict><v:rect id="r1" style="${style}width:50pt;height:20pt" fillcolor="red"/></w:pict></w:r>`
const BY_A = 'w:id="4" w:author="A" w:date="2026-01-01T00:00:00Z"'
const rule = anchor(shape(9525), 9525)

/** the content, and the tags that must each be in the file as often as before */
const BOTH: Record<string, [xml: string, tags: string[]]> = {
  'a line drawn next to the text': [rule, ['w:drawing', 'wps:wsp']],
  'an inserted shape': [`<w:ins ${BY_A}>${rule}</w:ins>`, ['w:ins', 'w:drawing']],
  'a deleted shape': [`<w:del ${BY_A}>${rule}</w:del>`, ['w:del', 'w:drawing']],
  'an inline picture': [inline(picture), ['w:drawing', 'pic:pic']],
  'an anchored picture': [anchor(picture), ['w:drawing', 'pic:pic']],
  'a picture whose file is missing': [
    inline(picture.replace('rIdImg', 'rIdNone')),
    ['w:drawing', 'pic:pic'],
  ],
  'an inline VML shape': [vml(''), ['w:pict', 'v:rect']],
  'an absolute position tab': [
    '<w:r><w:tab/><w:ptab w:relativeTo="margin" w:alignment="center" w:leader="none"/><w:t>mid</w:t></w:r>',
    ['w:tab', 'w:ptab'],
  ],
  'an editable range of a protected document': [
    `<w:permStart w:id="9" w:edGrp="everyone"/>${text('free')}<w:permEnd w:id="9"/>`,
    ['w:permStart', 'w:permEnd'],
  ],
  'a phonetic guide': [
    '<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="center"/></w:rubyPr><w:rt><w:r><w:t>rt</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>base</w:t></w:r></w:rubyBase></w:ruby></w:r>',
    ['w:ruby', 'w:rt'],
  ],
  'a smart tag': [
    `<w:smartTag w:uri="urn:x" w:element="place"><w:smartTagPr><w:attr w:name="a" w:val="b"/></w:smartTagPr>${text('Hanoi')}</w:smartTag>`,
    ['w:smartTag', 'w:smartTagPr'],
  ],
  'custom XML around text': [
    `<w:customXml w:uri="urn:x" w:element="c">${text('data')}</w:customXml>`,
    ['w:customXml'],
  ],
  'text with a forced direction': [
    `<w:bdo w:val="rtl">${text('over')}</w:bdo><w:dir w:val="rtl">${text('embed')}</w:dir>`,
    ['w:bdo', 'w:dir'],
  ],
  'an index entry with options': [
    `${fieldChar('begin')}${instr(' XE "Term" \\t "See other" \\b ')}${fieldChar('end')}`,
    ['w:fldChar', 'w:instrText'],
  ],
  'a bookmark': [
    `<w:bookmarkStart w:id="3" w:name="bm"/>${text('mark')}<w:bookmarkEnd w:id="3"/>`,
    ['w:bookmarkStart', 'w:bookmarkEnd'],
  ],
}
/** a body paragraph with one of these is a protected block; in a cell its text is edited */
const CELL_ONLY: typeof BOTH = {
  'a field in the instruction of a field': [
    `${fieldChar('begin')}${instr(' IF ')}${page}${instr(' = 1 "first" "other" ')}${fieldChar('separate')}${text('first')}${fieldChar('end')}`,
    ['w:fldChar', 'w:instrText'],
  ],
  'a field in the result of a field': [
    `${fieldChar('begin')}${instr(' IF 1 = 1 ')}${fieldChar('separate')}${text('p ')}${page}${fieldChar('end')}`,
    ['w:fldChar', 'w:instrText'],
  ],
  'an empty simple field': ['<w:fldSimple w:instr=" DOCPROPERTY Company "/>', ['w:fldSimple']],
  'a merge number': [
    `<w:fldSimple w:instr=" MERGEREC ">${text('1')}</w:fldSimple>`,
    ['w:fldSimple'],
  ],
  'a field without a result': [
    `${fieldChar('begin')}${instr(' SET mark "x" ')}${fieldChar('end')}`,
    ['w:fldChar', 'w:instrText'],
  ],
  'an inline shape': [inline(shape(300000)), ['w:drawing', 'wps:wsp']],
  'an anchored shape': [anchor(shape(300000)), ['w:drawing', 'wps:wsp']],
  'an inline chart': [inline(chart), ['w:drawing', 'c:chart']],
  'an anchored VML shape': [vml('position:absolute;z-index:1;'), ['w:pict', 'v:rect']],
}

const editors: Editor[] = []
afterEach(() => editors.splice(0).forEach((e) => e.destroy()))

async function open(where: 'body' | 'cell', xml: string) {
  const p = `<w:p>${text('before ')}${xml}${text(' after')}</w:p>`
  const bodyXml =
    where === 'body'
      ? `${p}<w:p/>`
      : `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>${p}</w:tc></w:tr></w:tbl><w:p/>`
  const parsed = await parseDocx(
    await buildDocx({
      bodyXml,
      extraRels:
        `<Relationship Id="rIdImg" Type="${REL}/image" Target="media/i.png"/>` +
        `<Relationship Id="rIdChart" Type="${REL}/chart" Target="charts/c.xml"/>`,
      extraParts: [
        { path: 'word/media/i.png', xml: PNG as never, contentType: 'image/png' },
        {
          path: 'word/charts/c.xml',
          xml: '<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>',
          contentType: 'application/vnd.openxmlformats-officedocument.drawingml.chart+xml',
        },
      ],
    }),
  )
  const editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: blocksToPmDoc(parsed.blocks) as never,
  })
  editors.push(editor)
  let at = -1
  editor.state.doc.descendants((node, pos) => {
    if (at === -1 && node.isText && node.text!.startsWith('before')) at = pos
  })
  expect(at).toBeGreaterThan(-1)
  const save = async () => {
    const plan = pmDocToSavePlan(editor.getJSON() as never, parsed.blocks)
    const zip = await JSZip.loadAsync(await saveDocx(parsed, plan.saveBlocks))
    return zip.file('word/document.xml')!.async('string')
  }
  return { editor, at, save }
}

const count = (xml: string, tag: string) =>
  xml.match(new RegExp(`<${tag}(?=[\\s/>])`, 'g'))?.length ?? 0

const EDITS: Record<string, [edit: (editor: Editor, at: number) => void, shows: RegExp]> = {
  typing: [(e, at) => e.view.dispatch(e.state.tr.insertText('Zq', at + 1)), />bZqefore /],
  formatting: [
    (e, at) =>
      e
        .chain()
        .setTextSelection({ from: at, to: at + 3 })
        .setMark('bold')
        .run(),
    /<w:b\/>/,
  ],
  splitting: [
    (e, at) => e.view.dispatch(e.state.tr.split(at + 3)),
    />bef<[\s\S]*<w:p>[\s\S]*>ore /,
  ],
}

for (const where of ['body', 'cell'] as const)
  describe(`next to edited text in a ${where === 'body' ? 'paragraph' : 'table cell'}`, () => {
    for (const [name, [xml, tags]] of Object.entries(
      where === 'body' ? BOTH : { ...BOTH, ...CELL_ONLY },
    ))
      it(`${name} stays, once`, async () => {
        for (const [edit, [run, shows]] of Object.entries(EDITS)) {
          const { editor, at, save } = await open(where, xml)
          run(editor, at)
          const saved = await save()
          expect(saved, edit).toMatch(shows)
          for (const tag of tags) expect(count(saved, tag), `${tag}, ${edit}`).toBe(count(xml, tag))
        }
      })

    it('the options of an index entry are written back', async () => {
      const { editor, at, save } = await open(where, BOTH['an index entry with options']![0])
      EDITS.typing![0](editor, at)
      expect(await save()).toContain(' XE "Term" \\t "See other" \\b ')
    })

    it('an emoji from Word shows and stays', async () => {
      const emoji =
        '<w:r><mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="1F600"/></mc:Choice><mc:Fallback><w:t>\u{1F600}</w:t></mc:Fallback></mc:AlternateContent></w:r>'
      for (const [edit, [run]] of Object.entries(EDITS)) {
        const { editor, at, save } = await open(where, emoji)
        expect(editor.getText(), edit).toContain('before \u{1F600} after')
        run(editor, at)
        expect((await save()).split('\u{1F600}'), edit).toHaveLength(2)
      }
    })

    it('a picture the user deleted does not come back', async () => {
      for (const xml of [inline(picture), anchor(picture)]) {
        const { editor, save } = await open(where, xml)
        let at = -1
        editor.state.doc.descendants((node, pos) => {
          if (/image/i.test(node.type.name)) at = pos
        })
        expect(at).toBeGreaterThan(-1)
        editor.view.dispatch(editor.state.tr.delete(at, at + 1))
        const saved = await save()
        expect(count(saved, 'w:drawing')).toBe(0)
        expect(saved).toContain('before ')
      }
    })
  })
