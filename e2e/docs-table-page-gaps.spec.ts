/**
 * Pages that end inside a table row. The canvas used to draw a dashed line there
 * and glue the two pages together, for a table nested in a cell (one read-only
 * node) and for a row whose columns both go on; now each page is a sheet of its own.
 */
import { test, expect } from '@playwright/test'
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import JSZip from 'jszip'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl } from './helpers'

const W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
const para = (text: string) =>
  `<w:p><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr><w:r><w:t>${text}</w:t></w:r></w:p>`
const borders =
  '<w:tblBorders>' +
  ['top', 'left', 'bottom', 'right', 'insideH', 'insideV']
    .map((s) => `<w:${s} w:val="single" w:sz="4" w:space="0" w:color="000000"/>`)
    .join('') +
  '</w:tblBorders>'

async function docxOf(body: string): Promise<Buffer> {
  const zip = new JSZip()
  zip.file(
    '[Content_Types].xml',
    '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
  )
  zip.file(
    '_rels/.rels',
    '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
  )
  zip.file(
    'word/document.xml',
    `<?xml version="1.0" encoding="UTF-8"?><w:document ${W}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>`,
  )
  return zip.generateAsync({ type: 'nodebuffer' })
}

const lines = (n: number) => Array.from({ length: n }, (_, i) => para(`Line ${i}`)).join('')
const cell = (width: number, content: string, props = '') =>
  `<w:tc><w:tcPr><w:tcW w:w="${width}" w:type="dxa"/>${props}</w:tcPr>${content}</w:tc>`
const table = (widths: number[], rows: string) =>
  `<w:tbl><w:tblPr><w:tblW w:w="${widths.reduce((a, b) => a + b, 0)}" w:type="dxa"/>${borders}</w:tblPr><w:tblGrid>${widths.map((w) => `<w:gridCol w:w="${w}"/>`).join('')}</w:tblGrid>${rows}</w:tbl>`

/** 30 lines, then a one-cell table with a 20-row table inside it, then a paragraph */
function nestedDocx(): Promise<Buffer> {
  const rows = Array.from(
    { length: 20 },
    (_, i) => `<w:tr>${cell(3000, para(`Row ${i}.`))}${cell(3000, para(`Value ${i}.`))}</w:tr>`,
  ).join('')
  const outer = cell(9000, para('Worksheet') + table([3000, 3000], rows) + para('Answer'))
  return docxOf(lines(30) + table([9000], `<w:tr>${outer}</w:tr>`) + para('After the table'))
}

/** 20 lines, then a lesson-plan table: a repeated header row and one row over three
 *  pages, with steps on the left, a long paragraph between shorter ones in the
 *  middle and a short centered cell on the right */
function lessonDocx(): Promise<Buffer> {
  const steps = Array.from({ length: 85 }, (_, i) => para(`Step ${i}.`)).join('')
  const words = Array.from({ length: 200 }, (_, i) => `w${i}`).join(' ')
  const notes = Array.from({ length: 30 }, (_, i) => para(`Note ${i}.`)).join('')
  const head = `<w:tr><w:trPr><w:tblHeader/></w:trPr>${cell(4000, para('Teacher'))}${cell(3500, para('Product'))}${cell(1500, para('Time'))}</w:tr>`
  const row = `<w:tr>${cell(4000, steps)}${cell(3500, para('Intro') + para(words) + notes)}${cell(1500, para('45 min'), '<w:vAlign w:val="center"/>')}</w:tr>`
  return docxOf(lines(20) + table([4000, 3500, 1500], head + row) + para('After the table'))
}

test('the page turns between the rows of a table inside a cell', async () => {
  test.setTimeout(120_000)
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'nested-page-')))
  const path = join(dir, 'nested.docx')
  writeFileSync(path, await nestedDocx())
  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'docs-nested-table-page',
    openFile: path,
  })
  try {
    const page = await waitForPageWithUrl(launched.app, '://docs/')
    const gap = page.locator('.doc-nested-table tr.page-gap')
    await expect(gap).toHaveCount(1, { timeout: 30_000 })
    await expect(page.locator('.page-cut-overlay')).toHaveCount(0)

    // both sides of the turn: the first sheet is as tall as the paper (A4, 1123px)
    const seen = await gap.evaluate((el) => {
      const r = el.getBoundingClientRect()
      const mt = parseFloat((el as HTMLElement).style.getPropertyValue('--gap-mt'))
      const paper = document.querySelector('.doc-page')!.getBoundingClientRect()
      const fill = el.querySelector('.page-gap-table-fill')!.getBoundingClientRect()
      return {
        sheet: r.bottom - mt - 28 - paper.top,
        fillOff: Math.abs(fill.left - paper.left) + Math.abs(fill.width - paper.width),
        before: el.previousElementSibling!.textContent,
        after: el.nextElementSibling!.textContent,
      }
    })
    expect(Math.abs(seen.sheet - 1123)).toBeLessThan(6)
    expect(seen.fillOff).toBeLessThan(1)
    const rowNo = Number(/Row (\d+)/.exec(seen.after!)![1])
    expect(seen.before).toContain(`Row ${rowNo - 1}.`)

    // typing in the first row after the turn reaches that row's cell in the file
    await gap.locator('xpath=following-sibling::tr[1]/td[2]').click()
    await page.keyboard.press('End')
    await page.keyboard.type(' typed')
    await page.locator('.doc-page > p', { hasText: 'After the table' }).click()
    await expect(gap).toHaveCount(1)
    const xml = async () => {
      await page.evaluate(() =>
        (window as unknown as { __aidocs: { save: () => Promise<boolean> } }).__aidocs.save(),
      )
      return (await JSZip.loadAsync(readFileSync(path))).file('word/document.xml')!.async('string')
    }
    await expect.poll(xml, { timeout: 15_000 }).toContain(`Value ${rowNo}. typed`)
    expect((await xml()).match(/Value \d+\./g)).toHaveLength(20)
  } finally {
    await closeAndSaveVideo(launched, 'docs-nested-table-page')
    rmSync(dir, { recursive: true, force: true })
  }
})

test('a row whose columns both go on turns the page in each of them', async () => {
  test.setTimeout(120_000)
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'split-row-')))
  const path = join(dir, 'lesson.docx')
  writeFileSync(path, await lessonDocx())
  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'docs-split-row-page',
    openFile: path,
  })
  try {
    const page = await waitForPageWithUrl(launched.app, '://docs/')
    const gaps = page.locator('.doc-table .page-gap')
    await expect(gaps).toHaveCount(2, { timeout: 30_000 })
    await expect(page.locator('.page-gap-cut')).toHaveCount(0)
    const read = () =>
      page.evaluate(() => {
        const pm = document.querySelector('.doc-page')!.getBoundingClientRect()
        const row = document.querySelector<HTMLTableRowElement>('tr.page-split-row')!
        const [left, middle, right] = Array.from(row.cells)
        const boxes = (td: Element) =>
          Array.from(td.querySelectorAll('.page-split-gap'), (w) => {
            const r = w.firstElementChild!.getBoundingClientRect()
            // the line after the gap: the next paragraph, or this one's next characters
            const p = w.parentElement!.closest('p')
            const range = document.createRange()
            if (p) range.setStart(w.nextSibling!, 0)
            else range.setStart(w.nextElementSibling!.firstChild!, 0)
            range.setEnd(range.startContainer, 1)
            const line = range.getBoundingClientRect()
            return { top: r.top, height: w.scrollHeight, line: line.top }
          })
        let from = pm.top
        const sheets = Array.from(document.querySelectorAll<HTMLElement>('.page-gap'), (g) => {
          const r = g.getBoundingClientRect()
          const bottom = r.top + parseFloat(g.style.getPropertyValue('--gap-mb'))
          const sheet = bottom - from
          from = r.bottom - parseFloat(g.style.getPropertyValue('--gap-mt'))
          return { sheet, left: r.left - pm.left, over: r.width - pm.width }
        })
        const time = right.querySelector('p')!.getBoundingClientRect()
        const rowTop = row.getBoundingClientRect().top
        return {
          left: boxes(left),
          middle: boxes(middle),
          right: boxes(right).length,
          time: (time.top + time.bottom) / 2,
          firstFragment: (rowTop + boxes(left)[0].top) / 2,
          sheets,
          heads: Array.from(row.querySelectorAll('.page-split-header'), (h) => h.textContent),
        }
      })
    const seen = await read()
    expect(seen.left).toHaveLength(2)
    expect(seen.middle).toHaveLength(2)
    expect(seen.right).toBe(0)
    seen.left.forEach((gap, i) => {
      // the gaps stand side by side, and both columns open the page on the same line
      expect(Math.abs(gap.top - seen.middle[i].top)).toBeLessThan(3)
      expect(Math.abs(gap.line - seen.middle[i].line)).toBeLessThan(3)
    })
    expect(Math.abs(seen.time - seen.firstFragment)).toBeLessThan(4)
    expect(seen.heads).toEqual(['TeacherProductTime', 'TeacherProductTime'])
    expect(seen.sheets).toHaveLength(2)
    for (const s of seen.sheets) {
      expect(Math.abs(s.sheet - 1123)).toBeLessThan(6)
      expect(Math.abs(s.left)).toBeLessThan(1)
      expect(Math.abs(s.over)).toBeLessThan(1)
    }

    // once loading is over the page is left alone (a loop would never go quiet)
    const changes = () =>
      page.evaluate(
        () =>
          new Promise<number>((done) => {
            let n = 0
            const watch = new MutationObserver((list) => (n += list.length))
            watch.observe(document.querySelector('.doc-page')!, {
              subtree: true,
              childList: true,
              attributes: true,
            })
            setTimeout(() => (watch.disconnect(), done(n)), 1500)
          }),
      )
    await expect.poll(changes, { timeout: 20_000 }).toBe(0)

    // typing in the first line below the gap, and across it with the arrow keys
    const below = page.locator('.page-split-gap + p', { hasText: 'Step' }).first()
    const step = /Step (\d+)\./.exec((await below.textContent())!)![1]
    await below.click()
    await page.keyboard.press('End')
    await page.keyboard.type(' typed')
    await page.keyboard.press('ArrowUp')
    await page.keyboard.press('End')
    await page.keyboard.type(' above')
    await expect(gaps).toHaveCount(2)
    await expect(page.locator('.page-gap-cut')).toHaveCount(0)
    const text = async () => {
      await page.evaluate(() =>
        (window as unknown as { __aidocs: { save: () => Promise<boolean> } }).__aidocs.save(),
      )
      const zip = await JSZip.loadAsync(readFileSync(path))
      return (await zip.file('word/document.xml')!.async('string')).replace(/<[^>]+>/g, '|')
    }
    await expect.poll(text, { timeout: 15_000 }).toContain(`Step ${step}. typed`)
    const saved = await text()
    expect(saved).toContain(`Step ${Number(step) - 1}. above`)
    expect(saved.match(/Teacher/g)).toHaveLength(1)
    expect(saved.match(/Step \d+\./g)).toHaveLength(85)
    // still one line after the other in both columns
    const after = await read()
    after.left.forEach((gap, i) =>
      expect(Math.abs(gap.line - after.middle[i].line)).toBeLessThan(3),
    )
  } finally {
    await closeAndSaveVideo(launched, 'docs-split-row-page')
    rmSync(dir, { recursive: true, force: true })
  }
})
