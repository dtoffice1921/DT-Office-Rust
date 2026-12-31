import { mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { PDFDocument } from 'pdf-lib'
import { closeAndSaveVideo, launchShell, screenshotPath, waitForPageWithUrl } from './helpers'

test('"PDF to Word with AI Assistant" saves the PDF and loads it into Pdf2w', async () => {
  const dir = await realpath(await mkdtemp(join(tmpdir(), 'dtoffice-e2e-pdf2w-')))
  const path = join(dir, 'de-thi.pdf')
  const pdf = await PDFDocument.create()
  pdf.addPage([400, 600])
  await writeFile(path, await pdf.save())
  const launched = await launchShell({
    onboardingSeen: true,
    settings: { starPrompt: { resolved: true } },
    videoDir: 'pdf-to-pdf2w',
  })
  const { app, page } = launched
  try {
    await page.evaluate((file) => window.aiOffice.openPath(file), path)
    const editor = await waitForPageWithUrl(app, '://pdf/')
    await expect(editor.locator('.pdf-page').first()).toBeVisible()

    // an edit that is not on disk yet must be in the file the converter reads
    await editor.locator('.ribbon-tab', { hasText: 'Page' }).first().click()
    await editor.getByRole('button', { name: 'Rotate Right' }).first().click()
    await editor.locator('.ribbon-tab', { hasText: 'Home' }).first().click()
    const button = editor.getByRole('button', { name: 'PDF to Word with AI Assistant' })
    await expect(button).toBeVisible()
    await editor.screenshot({ path: screenshotPath('pdf-to-pdf2w-button') })
    await button.click()

    await expect(page.getByText('Đã chọn tệp PDF: de-thi.pdf')).toBeVisible()
    await expect(page.locator('input[value="de-thi_Word"]')).toBeVisible()
    await expect(page.locator('.tab-item.tab-home')).toHaveClass(/active/)
    await page.screenshot({ path: screenshotPath('pdf-to-pdf2w-loaded') })
    const saved = await PDFDocument.load(await readFile(path))
    expect(saved.getPage(0).getRotation().angle).toBe(90)

    // a second hand-over reaches the converter that is already on screen
    await page.locator('.tab-item', { hasText: 'de-thi.pdf' }).click()
    await button.click()
    await expect(page.getByText('Đã chọn tệp PDF: de-thi.pdf')).toBeVisible()
  } finally {
    await closeAndSaveVideo(launched, 'pdf-to-pdf2w')
    await rm(dir, { recursive: true, force: true })
  }
})
