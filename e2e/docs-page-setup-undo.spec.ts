import { test, expect, type Page } from '@playwright/test'
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import JSZip from 'jszip'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl, type LaunchedApp } from './helpers'

/**
 * Page setup is an edit like any other: undo takes it back one step at a time,
 * together with a section break inserted before it, and the saved file agrees
 * with the screen after every undo and redo. Home and End move the caret to the
 * edges of the visual line on every platform.
 */

const POLL = { timeout: 15_000, intervals: [250, 500, 1000] }
const LONG = Array.from({ length: 60 }, (_, i) => `gamma${i}`).join(' ')

interface AidocsWindow {
  __aidocs?: { editor?: any; save?: () => Promise<unknown> }
}

const part = (name: string, type: string, body: string): [string, string] => [
  name,
  `<?xml version="1.0" encoding="UTF-8"?><${type}>${body}</${type.split(' ')[0]}>`,
]

async function docx(paragraphs: string[]): Promise<Buffer> {
  const zip = new JSZip()
  const office = 'http://schemas.openxmlformats.org'
  const files = [
    part(
      '[Content_Types].xml',
      `Types xmlns="${office}/package/2006/content-types"`,
      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>',
    ),
    part(
      '_rels/.rels',
      `Relationships xmlns="${office}/package/2006/relationships"`,
      `<Relationship Id="rId1" Type="${office}/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>`,
    ),
    part(
      'word/document.xml',
      `w:document xmlns:w="${office}/wordprocessingml/2006/main"`,
      `<w:body>${paragraphs.map((t) => `<w:p><w:r><w:t>${t}</w:t></w:r></w:p>`).join('')}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body>`,
    ),
  ]
  for (const [name, xml] of files) zip.file(name, xml)
  return zip.generateAsync({ type: 'nodebuffer' })
}

test.describe('docs page setup undo and line edges', () => {
  let launched: LaunchedApp
  let editor: Page
  let dir: string
  let path: string

  test.beforeAll(async () => {
    dir = realpathSync(mkdtempSync(join(tmpdir(), 'dtoffice-e2e-setup-undo-')))
    path = join(dir, 'setup.docx')
    writeFileSync(path, await docx(['first', LONG, 'last']))
    launched = await launchShell({
      onboardingSeen: true,
      videoDir: 'docs-page-setup-undo',
      openFile: path,
    })
    editor = await waitForPageWithUrl(launched.app, '://docs/')
    await expect(editor.locator('.doc-page')).toContainText('last')
  })

  test.afterAll(async () => {
    if (launched) await closeAndSaveVideo(launched, 'docs-page-setup-undo')
    if (dir) rmSync(dir, { recursive: true, force: true })
  })

  /** pages, and whether they differ in size (only then each page has a sheet of its own) */
  const shown = () =>
    editor.evaluate(() => {
      const pages = Number(
        /of (\d+)/.exec(document.querySelector('.status-page')!.textContent!)![1],
      )
      const widths = [...document.querySelectorAll('.page-sheet')].map((el) =>
        Math.round(el.getBoundingClientRect().width),
      )
      return { pages, mixed: new Set(widths).size > 1 }
    })
  const savedSections = async () => {
    await editor.evaluate(() => (window as unknown as AidocsWindow).__aidocs!.save!())
    const zip = await JSZip.loadAsync(readFileSync(path))
    const xml = await zip.file('word/document.xml')!.async('string')
    return [...xml.matchAll(/<w:pgSz\b[^>]*w:w="(\d+)"/g)].map((m) => Number(m[1]))
  }
  const caret = () =>
    editor.evaluate(() => {
      const { state, view } = (window as unknown as AidocsWindow).__aidocs!.editor!
      const rect = window.getSelection()!.getRangeAt(0).getBoundingClientRect()
      const head = state.selection.head as number
      return {
        head,
        anchor: state.selection.anchor as number,
        size: state.doc.content.size as number,
        inView: rect.top > 0 && rect.bottom < window.innerHeight,
        offset: view.state.doc.resolve(head).parentOffset as number,
      }
    })
  const menuItem = (label: string) =>
    editor
      .locator('[data-rb-panel] button')
      .filter({ has: editor.locator('b', { hasText: new RegExp(`^${label}$`) }) })

  test('Home and End go to the edges of the visual line', async () => {
    const line = await editor.evaluate((word) => {
      const { state, view } = (window as unknown as AidocsWindow).__aidocs!.editor!
      let at = 0
      state.doc.descendants((n: any, pos: number) => {
        if (n.isText && n.text.includes(word)) at = pos + n.text.indexOf(word) + 2
      })
      const box = view.coordsAtPos(at)
      return { x: box.left, y: (box.top + box.bottom) / 2 }
    }, 'gamma20')
    await editor.mouse.click(line.x, line.y)
    await expect.poll(async () => (await caret()).offset, POLL).toBeGreaterThan(50)
    const start = await caret()

    await editor.keyboard.press('Home')
    await expect.poll(async () => (await caret()).head, POLL).toBeLessThan(start.head)
    const home = await caret()
    expect(home.offset).toBeGreaterThan(0)

    await editor.keyboard.press('Shift+End')
    await expect.poll(async () => (await caret()).head, POLL).toBeGreaterThan(start.head)
    const end = await caret()
    expect(end.anchor).toBe(home.head)
    expect(end.offset).toBeLessThan(LONG.length)

    // typing goes where the caret shows, at once
    await editor.keyboard.press('Home')
    await editor.keyboard.type('X')
    await expect(editor.locator('.doc-page')).toContainText(/ Xgamma\d+/)
    await editor.keyboard.press('ControlOrMeta+z')

    await editor.keyboard.press('ControlOrMeta+End')
    await expect.poll(async () => (await caret()).head, POLL).toBe(start.size - 1)
    await editor.keyboard.press('ControlOrMeta+Home')
    await expect.poll(async () => (await caret()).head, POLL).toBe(1)
    expect((await caret()).inView).toBe(true)
  })

  test('undo and redo page setup, and the section break before it', async () => {
    await editor.keyboard.press('ControlOrMeta+End')
    await editor.locator('.ribbon-tab', { hasText: /^Layout$/ }).click()
    const start = { pages: 1, mixed: false }
    const broken = { pages: 2, mixed: false }
    const a5 = { pages: 2, mixed: true }
    await expect.poll(shown, POLL).toEqual(start)

    await editor.getByRole('button', { name: 'Breaks', exact: true }).click()
    await menuItem('Next Page').click()
    await expect.poll(shown, POLL).toEqual(broken)
    await editor.getByRole('button', { name: 'Size', exact: true }).click()
    await menuItem('A5').click()
    await expect.poll(shown, POLL).toEqual(a5)

    const undo = () => editor.keyboard.press('ControlOrMeta+z')
    const redo = () => editor.keyboard.press('ControlOrMeta+Shift+z')
    await undo()
    await expect.poll(shown, POLL).toEqual(broken)
    await undo()
    await expect.poll(shown, POLL).toEqual(start)
    await redo()
    await expect.poll(shown, POLL).toEqual(broken)
    await redo()
    await expect.poll(shown, POLL).toEqual(a5)
    expect(await savedSections()).toEqual([11906, 8391])

    await undo()
    await expect.poll(shown, POLL).toEqual(broken)
    expect(await savedSections()).toEqual([11906, 11906])

    // a save without the break leaves nothing to write it from: redo must not
    // put a break on screen that the file will not hold
    await undo()
    await expect.poll(shown, POLL).toEqual(start)
    expect(await savedSections()).toEqual([11906])
    await redo()
    const { pages } = await shown()
    expect(await savedSections()).toHaveLength(pages)
  })
})
