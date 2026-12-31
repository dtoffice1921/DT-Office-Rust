import type { Editor } from '@tiptap/core'
import JSZip from 'jszip'
import { describe, expect, it } from 'vitest'
import { parseDocx, saveDocx, type HeaderFooter } from '@dtoffice/docx-engine'
import { buildDocx } from '../../../packages/docx-engine/tests/helpers/build-docx'
import { mountHfEditor } from '../src/renderer/editor/hf-editor'

/**
 * An edit in a header or footer is written over the part's own bytes: the edited
 * paragraph goes back to its place, everything else stays as it was.
 */

const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const NS = Object.entries({
  w: 'http://schemas.openxmlformats.org/wordprocessingml/2006/main',
  r: REL,
  wp: 'http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing',
  a: 'http://schemas.openxmlformats.org/drawingml/2006/main',
  pic: 'http://schemas.openxmlformats.org/drawingml/2006/picture',
  m: 'http://schemas.openxmlformats.org/officeDocument/2006/math',
  v: 'urn:schemas-microsoft-com:vml',
})
  .map(([prefix, uri]) => ` xmlns:${prefix}="${uri}"`)
  .join('')
const PNG = Uint8Array.from(
  atob(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  ),
  (c) => c.charCodeAt(0),
)
const run = (text: string) => `<w:r><w:t>${text}</w:t></w:r>`
const para = (content: string) =>
  `<w:p><w:pPr><w:pStyle w:val="Footer"/><w:jc w:val="center"/></w:pPr>${content}</w:p>`
const field = (instr: string, result: string) =>
  '<w:r><w:fldChar w:fldCharType="begin"/></w:r>' +
  `<w:r><w:instrText xml:space="preserve"> ${instr} </w:instrText></w:r>` +
  '<w:r><w:fldChar w:fldCharType="separate"/></w:r>' +
  `${run(result)}<w:r><w:fldChar w:fldCharType="end"/></w:r>`
const table = `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>${para(run('cell'))}</w:tc></w:tr></w:tbl>`
const logo =
  '<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="300000" cy="300000"/><wp:wrapNone/><wp:docPr id="8" name="Logo"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>'
/** the footer Word writes for Insert > Page Number */
const pageNumber = `<w:sdt><w:sdtPr><w:id w:val="1"/><w:docPartObj><w:docPartGallery w:val="Page Numbers (Bottom of Page)"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>${para(field('PAGE', '2'))}</w:sdtContent></w:sdt>`

/** opens the footer in its editor, edits it there and returns the saved part's content */
async function editFooter(content: string, edit: (editor: Editor) => void): Promise<string> {
  const parsed = await parseDocx(
    await buildDocx({
      bodyXml: '<w:p/>',
      extraRels: `<Relationship Id="rId20" Type="${REL}/footer" Target="footer1.xml"/>`,
      sectPrExtra: '<w:footerReference w:type="default" r:id="rId20"/>',
      extraParts: [
        {
          path: 'word/footer1.xml',
          xml: `<w:ftr${NS}>${content}</w:ftr>`,
          contentType: 'application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml',
        },
        {
          path: 'word/_rels/footer1.xml.rels',
          xml: `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdImg" Type="${REL}/image" Target="media/i.png"/></Relationships>`,
          contentType: 'application/vnd.openxmlformats-package.relationships+xml',
        },
        { path: 'word/media/i.png', xml: PNG as never, contentType: 'image/png' },
      ],
    }),
  )
  const part = parsed.hfParts!.rId20!
  const host = document.createElement('div')
  document.body.append(host)
  let committed: HeaderFooter | undefined
  const handle = mountHfEditor(host, {
    value: { text: part.text, pageNumber: part.hasPageNumber, paras: part.paras },
    pageNo: '3',
    pageTotal: '9',
    spellcheck: false,
    onCommit: (next) => (committed = next),
    onExit: () => host.remove(),
  })
  edit(handle.editor as Editor)
  handle.exit()
  expect(committed).toBeDefined()
  const saved = await saveDocx(
    parsed,
    [{ kind: 'original', docxIndex: parsed.blocks[0]!.docxIndex! }],
    { footer: committed },
  )
  const xml = await (await JSZip.loadAsync(saved)).file('word/footer1.xml')!.async('string')
  return xml.slice(xml.indexOf('>', xml.indexOf('<w:ftr')) + 1, xml.lastIndexOf('</w:ftr>'))
}

/** the position of a text in the strip editor */
function at(editor: Editor, text: string): number {
  let found = -1
  editor.state.doc.descendants((node, pos) => {
    if (found === -1 && node.isText && node.text!.includes(text))
      found = pos + node.text!.indexOf(text)
  })
  expect(found, text).toBeGreaterThan(-1)
  return found
}
const type = (before: string) => (editor: Editor) =>
  editor.view.dispatch(editor.state.tr.insertText('new ', at(editor, before)))
const edited = (text: string) => para(`<w:r><w:t xml:space="preserve">new ${text}</w:t></w:r>`)

describe('an edit in a header or footer', () => {
  it("keeps Word's own page number once, in its content control", async () => {
    expect(await editFooter(pageNumber + para(run('tail')), type('tail'))).toBe(
      pageNumber + edited('tail'),
    )
  })

  it('is written inside the content control the text stands in', async () => {
    const control = (content: string) =>
      `<w:sdt><w:sdtPr><w:alias w:val="Title"/></w:sdtPr><w:sdtContent>${content}</w:sdtContent></w:sdt>`
    const tail = para(run('tail'))
    expect(await editFooter(control(para(run('title'))) + tail, type('title'))).toBe(
      control(edited('title')) + tail,
    )
  })

  it('leaves text and tables in their order', async () => {
    const [one, two] = [para(run('one')), para(run('two'))]
    expect(await editFooter(one + table + two, type('two'))).toBe(one + table + edited('two'))
    expect(await editFooter(one + table + two, type('one'))).toBe(edited('one') + table + two)
    expect(await editFooter(one + table + two, type('cell'))).toBe(
      one + table.replace(para(run('cell')), edited('cell')) + two,
    )
  })

  it('puts a new paragraph after the one it was split from', async () => {
    const [one, two] = [para(run('one')), para(run('two'))]
    const split = await editFooter(one + table + two, (editor) =>
      editor.view.dispatch(editor.state.tr.split(at(editor, 'one') + 1)),
    )
    expect(split).toMatch(/>o<.*>ne<.*<w:tbl>.*>two</)
    expect(split.endsWith(two)).toBe(true)
  })

  it('keeps a logo anchored beside the text, and the text once', async () => {
    const saved = await editFooter(para(logo + run('School')), type('School'))
    expect(saved.match(/School/g)).toHaveLength(1)
    expect(saved).toContain('>new School<')
    expect(saved.match(/<w:drawing>/g)).toHaveLength(1)
    expect(saved.match(/<w:p>/g)).toHaveLength(1)
  })

  it('moves the logo of a deleted paragraph to the one after it, without an empty line', async () => {
    const saved = await editFooter(para(run('one')) + para(logo + run('School')), (editor) => {
      const pos = editor.state.doc.resolve(at(editor, 'School'))
      editor.view.dispatch(editor.state.tr.delete(pos.before(), pos.after()))
    })
    expect(saved).not.toContain('School')
    expect(saved.match(/<w:drawing>/g)).toHaveLength(1)
    expect(saved).toBe(para(run('one') + logo))
  })

  it('loses the table rows the user deleted, and the table with the last one', async () => {
    const row = (text: string) =>
      `<w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>${para(run(text))}</w:tc></w:tr>`
    const grid = (...rows: string[]) =>
      `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>${rows.join('')}</w:tbl>`
    const [one, two] = [para(run('one')), para(run('two'))]
    const deleteRows = (...texts: string[]) => {
      return (editor: Editor) => {
        for (const text of texts) {
          const pos = editor.state.doc.resolve(at(editor, text))
          editor.view.dispatch(editor.state.tr.delete(pos.before(1), pos.after(1)))
        }
      }
    }
    const footer = one + grid(row('a'), row('b')) + two
    expect(await editFooter(footer, deleteRows('a'))).toBe(one + grid(row('b')) + two)
    expect(await editFooter(footer, deleteRows('a', 'b'))).toBe(one + two)
  })

  it('keeps the format of a paragraph whose whole text is replaced', async () => {
    const replaceAll = (editor: Editor) => {
      editor.commands.selectAll()
      editor.commands.deleteSelection()
      const { state, view } = editor
      const handled = view.someProp('handleTextInput', (f) =>
        f(view, state.selection.from, state.selection.to, 'new', () => state.tr),
      )
      if (!handled) view.dispatch(state.tr.insertText('new'))
    }
    const bold = '<w:r><w:rPr><w:b/></w:rPr><w:t>old</w:t></w:r>'
    const saved = await editFooter(para(logo + bold), replaceAll)
    expect(saved).toContain('<w:pStyle w:val="Footer"/><w:jc w:val="center"/>')
    expect(saved).toMatch(/<w:b\/>.*<\/w:rPr><w:t[^>]*>new</)
    expect(saved.match(/<w:p>/g)).toHaveLength(1)
    expect(saved.match(/<w:drawing>/g)).toHaveLength(1)
  })

  it('empties the cells of a selection that spans several, and keeps them', async () => {
    const cell = (text: string) =>
      `<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>${text ? para(run(text)) : ''}</w:tc>`
    const grid = `<w:tbl><w:tblPr/><w:tblGrid>${'<w:gridCol w:w="2000"/>'.repeat(3)}</w:tblGrid><w:tr>${cell('left')}${cell('middle')}${cell('right')}</w:tr></w:tbl>`
    for (const key of ['Delete', 'x']) {
      const saved = await editFooter(grid + para(run('tail')), (editor) => {
        const { view } = editor
        editor.commands.setTextSelection({
          from: at(editor, 'left') + 2,
          to: at(editor, 'right') + 2,
        })
        const { from, to } = editor.state.selection
        const event = new KeyboardEvent('keydown', { key, cancelable: true })
        if (key === 'Delete')
          expect(view.someProp('handleKeyDown', (f) => f(view, event))).toBe(true)
        else
          expect(
            view.someProp('handleTextInput', (f) => f(view, from, to, key, () => view.state.tr)),
          ).toBe(true)
      })
      expect(saved.match(/<w:tc>/g)).toHaveLength(3)
      expect([...saved.matchAll(/<w:t(?: [^>]*)?>([^<]*)</g)].map((m) => m[1])).toEqual([
        key === 'x' ? 'lex' : 'le',
        'ght',
        'tail',
      ])
    }
  })

  it('keeps fields as fields', async () => {
    for (const instr of ['STYLEREF "Heading 1"', 'DATE \\@ "yyyy"', 'FILENAME', 'TITLE']) {
      const saved = await editFooter(para(run('Chapter ') + field(instr, 'One')), type('Chapter'))
      expect(saved).toContain(`<w:instrText xml:space="preserve"> ${instr} </w:instrText>`)
      expect(saved).toMatch(/fldCharType="separate"\/><\/w:r><w:r><w:t[^>]*>One</)
      expect(saved.match(/fldCharType="end"/g)).toHaveLength(1)
    }
  })

  it('keeps fields inside fields, and index entries', async () => {
    const mark = (kind: string) => `<w:r><w:fldChar w:fldCharType="${kind}"/></w:r>`
    const code = (instr: string) =>
      `<w:r><w:instrText xml:space="preserve">${instr}</w:instrText></w:r>`
    const cases = {
      inCode: `${mark('begin')}${code(' IF ')}${field('PAGE', '1')}${code(' = 1 "a" "b" ')}${mark('separate')}${run('a')}${mark('end')}`,
      inResult: `${mark('begin')}${code(' IF 1 = 1 ')}${mark('separate')}${run('p')}${field('PAGE', '1')}${mark('end')}`,
      silent: `${mark('begin')}${code(' SET m "x" ')}${mark('end')}`,
      empty: `${mark('begin')}${code(' DOCPROPERTY Company ')}${mark('separate')}${mark('end')}`,
      index: `${mark('begin')}${code(' XE "Term" \\b ')}${mark('end')}`,
    }
    const order = (xml: string) =>
      xml
        .match(/fldCharType="\w+"|<w:instrText[^>]*>[^<]*/g)!
        .map((part) => part.replace(/^.*[">](?=.)/, ''))
    for (const [name, xml] of Object.entries(cases)) {
      const saved = await editFooter(para(run('Chapter') + xml + run('tail')), type('Chapter'))
      expect(saved, name).toContain('>new Chapter<')
      expect(order(saved), name).toEqual(order(xml))
    }
  })

  it('keeps one element around text and a page number', async () => {
    const inside =
      run('Page') + field('PAGE', '1') + '<w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r>'
    const shells: Array<[open: string, close: string]> = [
      [
        '<w:sdt><w:sdtPr><w:id w:val="77"/><w:dataBinding w:xpath="/a" w:storeItemID="{1}"/></w:sdtPr><w:sdtContent>',
        '</w:sdtContent></w:sdt>',
      ],
      ['<w:hyperlink w:anchor="top">', '</w:hyperlink>'],
      ['<w:ins w:id="5" w:author="A">', '</w:ins>'],
      ['<w:smartTag w:uri="u" w:element="e">', '</w:smartTag>'],
    ]
    for (const [open, close] of shells) {
      const saved = await editFooter(para(run('Chapter') + open + inside + close), type('Chapter'))
      expect(saved.split(open), open).toHaveLength(2)
      const held = saved.slice(saved.indexOf(open), saved.indexOf(close))
      expect(held).toMatch(/>Page<.* PAGE .*fldCharType="end".*>bold</)
    }
  })

  it('keeps a formula and a phonetic guide', async () => {
    const math = '<m:oMath><m:r><m:t>x+1</m:t></m:r></m:oMath>'
    const ruby =
      '<w:ruby><w:rubyPr/><w:rt><w:r><w:t>rt</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>base</w:t></w:r></w:rubyBase></w:ruby>'
    const content = para(`${run('text')}${math}<w:r>${ruby}</w:r>`)
    const saved = await editFooter(content, type('text'))
    expect(saved).toContain('>new text<')
    expect(saved).toContain(math)
    expect(saved).toContain(ruby)
  })

  it('writes text of a box in the box', async () => {
    const box = (text: string) =>
      `<w:p><w:r><w:pict><v:shape id="b" style="width:90pt;height:20pt"><v:textbox><w:txbxContent>${text}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>`
    const tail = para(run('tail'))
    expect(await editFooter(box(para(run('boxed'))) + tail, type('tail'))).toBe(
      box(para(run('boxed'))) + edited('tail'),
    )
    expect(await editFooter(box(para(run('boxed'))) + tail, type('boxed'))).toBe(
      box(edited('boxed')) + tail,
    )
    // the text beside the box is edited in its own paragraph
    const beside = box(para(run('boxed'))).replace(/<\/w:p>$/, `${run('beside')}</w:p>`)
    const saved = await editFooter(beside, type('beside'))
    expect(saved.match(/boxed/g)).toHaveLength(1)
    expect(saved.match(/beside/g)).toHaveLength(1)
    expect(saved).toContain('>new beside<')
  })
})
