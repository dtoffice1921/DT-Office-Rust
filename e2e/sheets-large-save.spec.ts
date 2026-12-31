import { test, expect } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { copyFile, mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl } from './helpers'

const FIXTURE = resolve(__dirname, '../apps/sheets/fixtures/generated/compatibility-basic.xlsx')
const NAME_BOX = '[data-u-comp="defined-name"] input'
const ROWS = 3_000

function sheetXml(workbookPath: string): string {
  return execFileSync('unzip', ['-p', workbookPath, 'xl/worksheets/sheet1.xml'], {
    maxBuffer: 64 * 1024 * 1024,
  }).toString()
}

test('one command that makes thousands of merges can be saved', async () => {
  const scratch = await mkdtemp(join(tmpdir(), 'genoffice-sheets-e2e-'))
  const workbook = join(scratch, 'large-save.xlsx')
  await copyFile(FIXTURE, workbook)
  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'sheets-large-save',
    openFile: workbook,
  })
  try {
    const sheets = await waitForPageWithUrl(launched.app, '://sheets/')
    await sheets.waitForFunction(() => document.body.textContent?.includes('Sheet1'), null, {
      timeout: 30_000,
    })
    await sheets.waitForTimeout(1_500)

    const nameBox = sheets.locator(NAME_BOX)
    await nameBox.click()
    await nameBox.fill(`D1:E${ROWS}`)
    await nameBox.press('Enter')
    await sheets.waitForTimeout(500)
    await sheets.locator('[aria-label="Merge cells"]').first().click()
    await sheets.getByText('Merge Across', { exact: true }).click()
    await sheets.waitForTimeout(1_500)

    await launched.app.evaluate(({ webContents }) => {
      const wc = webContents.getAllWebContents().find((w) => w.getURL().includes('://sheets/'))
      wc?.send('menu:action', 'save')
    })
    await expect(() => {
      expect(sheetXml(workbook).match(/<mergeCell /g)?.length ?? 0).toBe(ROWS)
    }).toPass({ timeout: 30_000 })
    expect(sheetXml(workbook)).toContain(`ref="D${ROWS}:E${ROWS}"`)
  } finally {
    await closeAndSaveVideo(launched, 'sheets-large-save')
  }
})
