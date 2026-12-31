import { describe, expect, it } from 'vitest'
import { parseDocx, readSections } from '../src/index'
import { withoutFallbacks } from '../src/run-content'
import { buildDocx } from './helpers/build-docx'

const text = (value: string) => `<w:r><w:t xml:space="preserve">${value}</w:t></w:r>`
/** an emoji as Word's own picker writes it */
const EMOJI =
  '<w:r><w:rPr><mc:AlternateContent><mc:Choice Requires="w16se"/><mc:Fallback><w:rFonts w:ascii="Segoe UI Emoji"/></mc:Fallback></mc:AlternateContent></w:rPr>' +
  '<mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="1F600"/></mc:Choice><mc:Fallback><w:t>😀</w:t></mc:Fallback></mc:AlternateContent></w:r>'
const MC = 'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"'

async function shown(xml: string): Promise<string> {
  const { blocks } = await parseDocx(await buildDocx({ bodyXml: `<w:p>${xml}</w:p><w:p/>` }))
  const [first] = blocks
  return (first?.runs ?? []).map((run) => run.text).join('')
}

describe('text only some versions of Word write', () => {
  it('shows an emoji and the text of custom XML', async () => {
    expect(await shown(text('a ') + EMOJI + text(' b'))).toBe('a 😀 b')
    expect(await shown(`<w:customXml w:element="c">${text('inside')}</w:customXml>`)).toBe('inside')
  })

  it('takes one branch of a choice between runs, and none of a drawing', async () => {
    const pick = (choice: string, fallback: string) =>
      `<mc:AlternateContent><mc:Choice Requires="w14">${choice}</mc:Choice><mc:Fallback>${fallback}</mc:Fallback></mc:AlternateContent>`
    expect(await shown(pick(text('new'), text('old')))).toBe('new')
    expect(await shown(pick('', text('old')))).toBe('old')
    expect(await shown(text('x') + `<w:r>${pick('<w:drawing/>', '<w:t>twin</w:t>')}</w:r>`)).toBe(
      'x',
    )
  })

  it('reads the date and page blocks of old files as fields', async () => {
    const { blocks } = await parseDocx(
      await buildDocx({
        bodyXml:
          '<w:p><w:r><w:t xml:space="preserve">p </w:t><w:pgNum/><w:t xml:space="preserve"> of </w:t><w:yearLong/></w:r></w:p><w:p/>',
      }),
    )
    const runs = blocks[0]?.runs ?? []
    expect(runs.map((run) => run.instrField ?? run.text)).toEqual([
      'p ',
      'PAGE',
      ' of ',
      'DATE \\@ "yyyy"',
    ])
    expect(runs[3]!.text).toBe(String(new Date().getFullYear()))
  })

  it('shows an emoji in a header', async () => {
    const parsed = await parseDocx(
      await buildDocx({
        bodyXml: '<w:p/><w:sectPr><w:headerReference w:type="default" r:id="rIdHead"/></w:sectPr>',
        extraRels:
          '<Relationship Id="rIdHead" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>',
        extraParts: [
          {
            path: 'word/header1.xml',
            xml: `<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" ${MC}><w:p>${text('top ')}${EMOJI}</w:p></w:hdr>`,
            contentType:
              'application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml',
          },
        ],
      }),
    )
    expect(JSON.stringify([parsed.headerText, readSections(parsed)])).toContain('😀')
  })

  it('still drops the legacy twin of a drawing', () => {
    const drawing = `<mc:AlternateContent><mc:Choice Requires="wps"><w:drawing/></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent>`
    expect(withoutFallbacks(drawing)).not.toContain('w:pict')
    expect(withoutFallbacks(drawing)).toContain('<w:drawing/>')
  })
})
