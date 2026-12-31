import { test, expect } from '@playwright/test'
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import JSZip from 'jszip'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl } from './helpers'

/**
 * Layout > Breaks follows Word: Page / Column / Text Wrapping under "Page
 * Breaks" and the four section breaks below. Each item lands as the matching
 * OOXML on save; Insert > Cover Page offers "Remove Current Cover Page" only
 * while a gallery cover exists and removing it leaves the body untouched.
 */

interface AidocsWindow {
  __aidocs?: {
    editor?: unknown
    save?: () => Promise<unknown>
    getStatus?: () => string
  }
}

async function minimalDocx(): Promise<Buffer> {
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
    '<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Alpha paragraph</w:t></w:r></w:p><w:p><w:r><w:t>Beta paragraph</w:t></w:r></w:p><w:p><w:r><w:t>Gamma paragraph</w:t></w:r></w:p><w:p><w:r><w:t>Delta paragraph</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>',
  )
  return zip.generateAsync({ type: 'nodebuffer' })
}

async function documentXml(path: string): Promise<string> {
  const zip = await JSZip.loadAsync(readFileSync(path))
  return zip.file('word/document.xml')!.async('string')
}

test.describe('docs layout breaks menu', () => {
  let dir: string
  let docPath: string

  test.beforeEach(async () => {
    dir = realpathSync(mkdtempSync(join(tmpdir(), 'genoffice-e2e-breaks-')))
    docPath = join(dir, 'breaks.docx')
    writeFileSync(docPath, await minimalDocx())
  })

  test.afterEach(() => {
    rmSync(dir, { recursive: true, force: true })
  })

  test('typing right after a section break goes into the new section', async () => {
    test.setTimeout(120_000)
    const launched = await launchShell({
      onboardingSeen: true,
      videoDir: 'docs-section-break-caret',
      openFile: docPath,
    })
    try {
      const page = await waitForPageWithUrl(launched.app, '://docs/')
      const insertBreak = async (after: string, label: string) => {
        await page.locator('.doc-page p', { hasText: after }).click()
        await page.keyboard.press('End')
        await page.getByRole('button', { name: 'Breaks', exact: true }).click()
        await page
          .locator('[data-rb-panel] button')
          .filter({ has: page.locator('b', { hasText: new RegExp(`^${label}$`) }) })
          .click()
      }
      const breaks = page.locator('.doc-page .doc-protected-sectbreak')
      await page.locator('.ribbon-tab', { hasText: /^Layout$/ }).click()

      // the break itself used to be selected, so the first key replaced it
      await insertBreak('Alpha', 'Next Page')
      await expect(breaks).toHaveCount(1)
      await page.keyboard.type('New ')
      await expect(page.locator('.doc-page p', { hasText: 'New Beta paragraph' })).toHaveCount(1)
      await expect(breaks).toHaveCount(1)

      // at the end of the document the new section starts with an empty paragraph
      await insertBreak('Delta', 'Continuous')
      await expect(breaks).toHaveCount(2)
      await page.keyboard.type('Epsilon')
      await expect(breaks).toHaveCount(2)
      await page.evaluate(() => (window as unknown as AidocsWindow).__aidocs!.save!())
      await expect
        .poll(async () => (await documentXml(docPath)).match(/<w:sectPr/g)?.length)
        .toBe(3)
      const text = (await documentXml(docPath)).replace(/<[^>]+>/g, '|')
      expect(text).toMatch(/Alpha paragraph\|+New Beta paragraph\|.*Delta paragraph\|+Epsilon/)
    } finally {
      await closeAndSaveVideo(launched, 'docs-section-break-caret')
    }
  })

  test('page, column, text wrapping and section breaks save as OOXML; cover page removal', async () => {
    test.setTimeout(180_000)
    const launched = await launchShell({
      onboardingSeen: true,
      videoDir: 'docs-layout-breaks',
      openFile: docPath,
    })
    const { app } = launched
    try {
      const page = await waitForPageWithUrl(app, '://docs/')
      await page.waitForFunction(
        () => Boolean((window as unknown as AidocsWindow).__aidocs?.editor),
        undefined,
        { timeout: 30_000 },
      )
      const para = (text: string) => page.locator('.doc-page p', { hasText: text }).first()
      const menuItem = (label: string) =>
        page
          .locator('[data-rb-panel] button')
          .filter({ has: page.locator('b', { hasText: new RegExp(`^${label}$`) }) })
      const openBreaks = async () => {
        await page.getByRole('button', { name: 'Breaks', exact: true }).click()
        await expect(page.locator('.layout-menu-head')).toHaveText([
          'Page Breaks',
          'Section Breaks',
        ])
      }

      await page.locator('.ribbon-tab', { hasText: /^Layout$/ }).click()

      await para('Alpha').click()
      await page.keyboard.press('End')
      await openBreaks()
      await menuItem('Continuous').click()
      // The status line is set in the same commit as the sections array, so
      // waiting on it waits on the break. The save it starts may still be
      // running below: the paper size must reach the new section either way
      // (section-page-numbering.test.ts covers the unsaved break on its own).
      await expect
        .poll(() => page.evaluate(() => (window as unknown as AidocsWindow).__aidocs!.getStatus!()))
        .toBe('Section break inserted (Continuous)')

      await para('Beta').click()
      await page.keyboard.press('End')
      await openBreaks()
      await menuItem('Column').click()
      await expect(page.locator('.doc-page br.doc-col-br')).toHaveCount(1)

      await para('Gamma').click()
      await page.keyboard.press('End')
      await openBreaks()
      await menuItem('Text Wrapping').click()
      await expect(page.locator('.doc-page br.doc-wrap-br')).toHaveCount(1)

      await para('Delta').click()
      await page.keyboard.press('End')
      await openBreaks()
      await menuItem('Page').click()

      await page.getByRole('button', { name: 'Margins', exact: true }).click()
      await menuItem('Mirrored').click()

      await page.getByRole('button', { name: 'Size', exact: true }).click()
      await expect(page.locator('[data-rb-panel] button b')).toHaveText([
        'Letter',
        'Legal',
        'Executive',
        'A3',
        'A4',
        'A5',
        'B4 (JIS)',
        'B5 (JIS)',
        'Tabloid',
        'Statement',
        'Envelope #10',
        'Envelope DL',
        'Envelope C5',
        'More Paper Sizes…',
      ])
      await menuItem('More Paper Sizes…').click()
      const dialog = page.locator('.modal', { hasText: 'Paper Size' })
      await dialog.getByLabel(/^Width/).fill('28 cm')
      await dialog.getByLabel(/^Height/).fill('20 cm')
      await dialog.getByLabel('Apply to').selectOption('document')
      await dialog.getByRole('button', { name: 'OK' }).click()

      expect(await page.evaluate(() => (window as unknown as AidocsWindow).__aidocs!.save!())).toBe(
        true,
      )
      // The save can land in stages, so wait for the finished condition before
      // reading. The marker has to be one that only the complete file has: the
      // pgMar this used to wait on is emitted in EVERY sectPr, so the poll was
      // satisfied as soon as the first section was written and handed the reads
      // below a half-saved document — the second section's pgSz was what went
      // missing. The landscape count reaching 2 cannot pass early.
      await expect
        .poll(
          () =>
            documentXml(docPath).then(
              (x) =>
                (x.match(/<w:pgSz w:w="15874" w:h="11339" w:orient="landscape"\/>/g) ?? []).length,
            ),
          { timeout: 15_000 },
        )
        .toBe(2)
      const xml = await documentXml(docPath)
      expect(xml).toContain('<w:br w:type="column"/>')
      expect(xml).toContain('<w:pageBreakBefore/>')
      expect(xml.match(/<w:sectPr>/g)).toHaveLength(2)
      expect(xml).toContain('<w:type w:val="continuous"/>')
      // width > height flips every section to landscape (Word's Paper tab behaviour)
      expect(xml.match(/<w:pgSz w:w="15874" w:h="11339" w:orient="landscape"\/>/g)).toHaveLength(2)
      expect(xml).toMatch(/<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1800"/)
      const settingsZip = await JSZip.loadAsync(readFileSync(docPath))
      expect(await settingsZip.file('word/settings.xml')!.async('string')).toContain(
        '<w:mirrorMargins/>',
      )

      await page.locator('.ribbon-tab', { hasText: /^Insert$/ }).click()
      const coverButton = page.getByRole('button', { name: 'Cover Page', exact: true })
      await coverButton.click()
      const remove = page.locator('.cover-gallery-remove')
      await expect(remove).toBeDisabled()
      await page.locator('.cover-card').first().click()
      await expect(page.locator('.doc-page p').first()).not.toHaveText(/Alpha/)

      await coverButton.click()
      await expect(remove).toBeEnabled()
      await remove.click()
      await expect(page.locator('.doc-page p').first()).toHaveText(/Alpha/)
      await expect(page.locator('.doc-page br.doc-col-br')).toHaveCount(1)
    } finally {
      await closeAndSaveVideo(launched, 'docs-layout-breaks')
    }
  })
})
