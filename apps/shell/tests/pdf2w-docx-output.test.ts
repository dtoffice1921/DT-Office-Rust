import { describe, expect, it } from 'vitest'
import JSZip from 'jszip'
import {
  buildExamDocxBytes,
  latexToOmmlXml,
  parseAndConvertToDocxBytes,
  renderMixedRunsXml,
  type Pdf2wFormatConfig,
} from '../src/renderer/src/Pdf2wModule'
import type { Pdf2wPageExtraction, Pdf2wQuestionItem } from '../src/shared/home-api'

const config: Pdf2wFormatConfig = {
  fontName: 'Calibri',
  fontSizePt: 11,
  lineSpacing: 1.15,
  marginTopBottomCm: 2,
  marginLeftRightCm: 2,
  highlightHeadings: true,
  calloutBoxes: true,
  zebraTables: true,
  pageNumbers: true,
  chatCardStyle: true,
  textAlign: 'left',
}

/** runs as "[B]bold|plain|{MATH}" */
const runs = (text: string) =>
  renderMixedRunsXml(text, { fontName: 'Calibri', fontSizePt: 11 })
    .replace(/<m:oMath>.*?<\/m:oMath>/g, '{MATH}|')
    .replace(/<w:rPr>(.*?)<\/w:rPr>/g, (_m, props: string) =>
      [props.includes('<w:b/>') && '[B]', props.includes('<w:i/>') && '[I]']
        .filter(Boolean)
        .join(''),
    )
    .replace(/<\/w:r>/g, '|')
    .replace(/<[^>]+>/g, '')
    .replace(/\|$/, '')

const documentXml = async (bytes: Uint8Array) =>
  (await JSZip.loadAsync(bytes)).file('word/document.xml')!.async('string')
const fromText = async (text: string, over: Partial<Pdf2wFormatConfig> = {}) =>
  documentXml(await parseAndConvertToDocxBytes(text, { ...config, ...over }))
const textOf = (xml: string) =>
  xml
    .replace(/<\/w:p>/g, '\n')
    .replace(/<[^>]+>/g, '')
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)

describe('text around formulas', () => {
  it('keeps the spaces between words and a formula', () => {
    expect(runs('Cho $x^2$ là số dương')).toBe('Cho |{MATH}| là số dương')
  })

  it('keeps braces and backslashes that belong to the text', () => {
    expect(runs('Tập hợp A = {1; 2; 3}')).toBe('Tập hợp A = {1; 2; 3}')
    expect(runs('C:\\Users\\tep.docx')).toBe('C:\\Users\\tep.docx')
  })

  it('reads whole LaTeX command names left outside a formula', () => {
    expect(runs('a \\leq b, a \\geq b, a \\neq b, \\left( x \\right)')).toBe(
      'a ≤ b, a ≥ b, a ≠ b, ( x )',
    )
  })

  it('formats emphasis that holds a formula', () => {
    expect(runs('**Câu $x^2$ đậm** thường')).toBe('[B]Câu |{MATH}|[B] đậm| thường')
    expect(runs('***cả hai*** và *nghiêng*')).toBe('[B][I]cả hai| và |[I]nghiêng')
    expect(runs('**Câu 1: **nội dung')).toBe('[B]Câu 1: |nội dung')
  })

  it('leaves prices and multiplication signs alone', () => {
    expect(runs('Giá 5$ và 10$ một cái')).toBe('Giá 5$ và 10$ một cái')
    expect(runs('2 * 3 * 4 = 24')).toBe('2 * 3 * 4 = 24')
  })

  it('writes a system of equations as an equation', () => {
    const omml = latexToOmmlXml(
      String.raw`\left\{ \begin{matrix} x+y=1 \\ x-y=2 \end{matrix} \right.`,
    )
    expect(omml).toContain('<m:begChr m:val="{"/>')
  })
})

describe('blocks', () => {
  it('keeps the lines, lists and formulas of a quote in its box', async () => {
    const xml = await fromText('> Dòng một\n> - Mục\n> $$x^2 + 1$$\n> Dòng cuối\n\nBên ngoài')
    const box = xml.slice(xml.indexOf('<w:tbl>'), xml.indexOf('</w:tbl>'))
    expect(textOf(box)).toEqual(['Dòng một', '• Mục', 'x2+ 1', 'Dòng cuối'])
    expect(box).toContain('<m:oMathPara>')
  })

  it('renders tables and headings inside a chat card', async () => {
    const xml = await fromText('### 🤖 Trợ lý AI\n## Tiêu đề\n| a | b |\n|---|---|\n| 1 | 2 |')
    expect(xml.match(/<w:tbl>/g)).toHaveLength(2)
    expect(textOf(xml)).toContain('Tiêu đề')
  })

  it('leaves code fences as they are written', async () => {
    const xml = await fromText('```\nprice = $$a$$ {x}\n```')
    expect(textOf(xml)).toEqual(['price = $$a$$ {x}'])
  })

  it('does not split a table cell at a bar inside a formula', async () => {
    const xml = await fromText('| Biểu thức | Giá trị |\n|---|---|\n| $|x-1|$ | a \\| b')
    const rows = xml.match(/<w:tr>.*?<\/w:tr>/gs)!
    expect(rows.map((row) => row.match(/<w:tc>/g)!.length)).toEqual([2, 2])
    expect(textOf(rows[1]!)[1]).toBe('a | b')
  })

  it('takes headings of every level and lists them in the navigation pane', async () => {
    const xml = await fromText('##### Nhỏ')
    expect(textOf(xml)).toEqual(['Nhỏ'])
    expect(xml).toContain('<w:outlineLvl w:val="3"/>')
  })
})

describe('exam pages', () => {
  const question = (over: Partial<Pdf2wQuestionItem>): Pdf2wQuestionItem => ({
    question_label: 'Câu 1',
    part_type: 'PART_1',
    stem_text: 'Đề bài',
    ...over,
  })
  const exam = async (...questions: Pdf2wQuestionItem[]) => {
    const page: Pdf2wPageExtraction = { header_lines: [], section_headers: [], questions }
    return documentXml(await buildExamDocxBytes([page], config))
  }

  it('writes each option once, under one label', async () => {
    const lines = textOf(await exam(question({ options: ['A. 5 Wb', 'B. 6 Wb', '7 Wb'] })))
    expect(lines).toEqual(['Câu 1. Đề bài', 'A. 5 WbB. 6 WbC. 7 Wb'])
  })

  it('keeps every option and statement, also under the wrong part', async () => {
    const options = ['một', 'hai', 'ba', 'bốn', 'năm']
    const lines = textOf(await exam(question({ part_type: 'PART_3', options })))
    expect(lines.join('')).toContain('E. năm')
    const statements = ['s1', 's2', 's3', 's4', 's5']
    const rows = textOf(await exam(question({ part_type: 'PART_2', sub_statements: statements })))
    expect(rows).toContain('e) s5')
  })
})

describe('the order Word requires', () => {
  const order: Record<string, string[]> = {
    'w:pPr': ['w:pBdr', 'w:shd', 'w:tabs', 'w:spacing', 'w:ind', 'w:jc', 'w:outlineLvl'],
    'w:rPr': 'w:rFonts w:b w:bCs w:i w:iCs w:color w:sz w:szCs w:shd'.split(' '),
    'w:tcPr': 'w:tcW w:gridSpan w:vMerge w:tcBorders w:shd w:vAlign'.split(' '),
    'w:tblCellMar': ['w:top', 'w:left', 'w:bottom', 'w:right'],
  }

  it('is kept in every property list, and tables never touch', async () => {
    const xml =
      (await fromText(
        '# Đề\n> quote\n```\ncode\n```\n```\nmore\n```\n| a |\n|---|\n| 1 |\n- mục\n1. Mục\n---',
      )) +
      (await fromText('> một\n> hai', { calloutBoxes: false })) +
      (await documentXml(
        await buildExamDocxBytes(
          [
            {
              header_lines: ['Trường'],
              section_headers: ['PHẦN I'],
              questions: [
                {
                  question_label: 'Câu 1',
                  part_type: 'PART_2',
                  stem_text: 'x',
                  sub_statements: ['a', 'b'],
                  has_image: true,
                  image_position: 'RIGHT',
                  cropped_image_base64: 'AAAA',
                  data_table: { rows: [[{ text: 'x', is_header: true, rowspan: 1 }]] },
                },
              ],
            },
          ],
          config,
        ),
      ))
    for (const [parent, children] of Object.entries(order)) {
      for (const [, inner] of xml.matchAll(new RegExp(`<${parent}>(.*?)</${parent}>`, 'gs'))) {
        let depth = 0
        const names: string[] = []
        for (const [, close, name, self] of inner!.matchAll(/<(\/?)([\w:]+)[^>]*?(\/?)>/g)) {
          if (close) depth -= 1
          else {
            if (depth === 0) names.push(name!)
            if (!self) depth += 1
          }
        }
        const ranks = names.map((name) => children.indexOf(name))
        expect(ranks, `${parent}: ${names.join(' ')}`).not.toContain(-1)
        expect(ranks, parent).toEqual([...ranks].sort((a, b) => a - b))
      }
    }
    expect(xml).not.toMatch(/<\/w:tbl>\s*<w:tbl>/)
    expect(xml).not.toMatch(/<\/w:tbl>\s*<\/w:tc>/)
  })
})
