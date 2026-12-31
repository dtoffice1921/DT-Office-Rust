import { Editor } from '@tiptap/core'
import { parseDocx, readSections, saveDocx } from '@dtoffice/docx-engine'
import JSZip from 'jszip'
import { describe, expect, it } from 'vitest'
import { buildDocx } from '../../../packages/docx-engine/tests/helpers/build-docx'
import {
  blocksToPmDoc,
  pmDocOptions,
  pmDocToSavePlan,
  type PmNode,
} from '../src/renderer/editor/convert'
import { editorExtensions } from '../src/renderer/editor/extensions'

const run = (text: string) => `<w:r><w:t xml:space="preserve">${text}</w:t></w:r>`
const control = (id: number, extra: string, content: string) =>
  `<w:sdt><w:sdtPr><w:alias w:val="Field ${id}"/><w:tag w:val="f${id}"/><w:id w:val="${id}"/>` +
  `${extra}</w:sdtPr><w:sdtContent>${content}</w:sdtContent></w:sdt>`

/** open a body, run `edit` on the editor, save and return the new document.xml */
async function roundTrip(bodyXml: string, edit: (editor: Editor) => void): Promise<string> {
  const parsed = await parseDocx(await buildDocx({ bodyXml }))
  const editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: blocksToPmDoc(parsed.blocks, readSections(parsed), pmDocOptions(parsed)) as never,
  })
  try {
    edit(editor)
    const { saveBlocks } = pmDocToSavePlan(editor.getJSON() as PmNode, parsed.blocks)
    const zip = await JSZip.loadAsync(await saveDocx(parsed, saveBlocks))
    return await zip.file('word/document.xml')!.async('string')
  } finally {
    editor.destroy()
  }
}

/** position of `text` in the document */
function find(editor: Editor, text: string): { from: number; to: number } {
  let from = -1
  editor.state.doc.descendants((node, pos) => {
    const at = node.isText ? node.text!.indexOf(text) : -1
    if (from < 0 && at >= 0) from = pos + at
  })
  if (from < 0) throw new Error(`no "${text}"`)
  return { from, to: from + text.length }
}

const bold = (text: string) => (editor: Editor) => {
  const { from, to } = find(editor, text)
  editor.view.dispatch(editor.state.tr.addMark(from, to, editor.schema.marks.bold.create()))
}
const count = (xml: string, part: string) => xml.split(part).length - 1

describe('content controls inside a paragraph', () => {
  const body = `<w:p>${run('Name: ')}${control(11, '<w:showingPlcHdr/><w:text/>', run('Click here'))}${run(' end')}</w:p>`

  it('survive formatting elsewhere in the paragraph', async () => {
    const xml = await roundTrip(body, bold('Name'))
    expect(count(xml, '<w:sdt>')).toBe(1)
    expect(xml).toContain('<w:alias w:val="Field 11"/><w:tag w:val="f11"/><w:id w:val="11"/>')
    expect(xml).toContain('<w:showingPlcHdr/>')
    const inside = /<w:sdtContent>(.*?)<\/w:sdtContent>/.exec(xml)![1]
    expect(inside).toContain('Click here')
    expect(inside).not.toContain('end')
  })

  it('stay one control when part of their text is formatted', async () => {
    const xml = await roundTrip(body, bold('Click'))
    expect(count(xml, '<w:sdt>')).toBe(1)
    expect(/<w:sdtContent>(.*?)<\/w:sdtContent>/.exec(xml)![1].match(/<w:r>/g)).toHaveLength(2)
  })

  it('lose the placeholder state and the data binding with their old text', async () => {
    const bound = control(
      12,
      '<w:showingPlcHdr/><w:dataBinding w:xpath="/a" w:storeItemID="{1}"/><w:text/>',
      run('Old value'),
    )
    const type = (editor: Editor) => {
      const { from } = find(editor, 'value')
      editor.view.dispatch(editor.state.tr.insertText('new ', from))
    }
    const xml = await roundTrip(`<w:p>${run('A ')}${bound}</w:p>`, type)
    expect(xml).toContain('Old new value')
    expect(count(xml, '<w:sdt>')).toBe(1)
    expect(xml).not.toContain('showingPlcHdr')
    expect(xml).not.toContain('dataBinding')
    expect(xml).toContain('<w:text/>')
  })

  it('keep nested, neighbouring and id-less controls apart', async () => {
    const nested = control(1, '', run('out ') + control(2, '<w:text/>', run('in')) + run(' out'))
    const plain = `<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent>${run('X')}</w:sdtContent></w:sdt>`
    const xml = await roundTrip(`<w:p>${nested}${plain}${plain}${run(' tail')}</w:p>`, bold('tail'))
    expect(count(xml, '<w:sdt>')).toBe(4)
    expect(count(xml, '</w:sdt>')).toBe(4)
    const tags = xml.match(/<\/?w:sdt>|out|\bin\b|>X</g)!.join(' ')
    expect(tags).toBe(
      '<w:sdt> out <w:sdt> in </w:sdt> out </w:sdt> <w:sdt> >X< </w:sdt> <w:sdt> >X< </w:sdt>',
    )
  })

  it('hold old and tracked text together, and links and check boxes', async () => {
    const ins = `<w:ins w:id="5" w:author="A">${run('added')}</w:ins>`
    const box = control(4, '<w14:checkbox><w14:checked w14:val="0"/></w14:checkbox>', run('☐'))
    const link = `<w:hyperlink w:anchor="top">${run('link')}</w:hyperlink>`
    const xml = await roundTrip(
      `<w:p>${control(3, '', run('kept ') + ins + box + link)}${run(' tail')}</w:p>`,
      bold('tail'),
    )
    expect(count(xml, '<w:sdt>')).toBe(2)
    expect(xml).toMatch(/<w:id w:val="3"\/><\/w:sdtPr><w:sdtContent><w:r>/)
    expect(xml).toMatch(
      /kept .*<w:ins [^>]*>.*added.*<\/w:ins><w:sdt>.*☐.*<w:hyperlink.*link.*<\/w:hyperlink><\/w:sdtContent><\/w:sdt><w:r>/,
    )
  })

  it('stay in table cells', async () => {
    const cell = `<w:tc><w:p>${run('Cell ')}${control(21, '<w:text/>', run('value'))}</w:p></w:tc>`
    const xml = await roundTrip(
      `<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr>${cell}</w:tr></w:tbl><w:p/>`,
      bold('Cell'),
    )
    expect(count(xml, '<w:sdt>')).toBe(1)
    expect(xml).toContain('<w:id w:val="21"/>')
  })
})
