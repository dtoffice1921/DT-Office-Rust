import { test, expect, type Page } from '@playwright/test'
import { AI_ENTRY_POINTS_VISIBLE } from '@dtoffice/i18n'
import { closeAndSaveVideo, launchShell, screenshotPath, waitForPageWithUrl } from './helpers'

test.skip(AI_ENTRY_POINTS_VISIBLE, 'the AI entries are shown')

/** visible text and tips that name AI, as a reader meets them */
const aiWords = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('body *')]
      .filter((el) => el.getClientRects().length > 0 && !el.closest('.ai-dock'))
      .flatMap((el) => [
        ...[...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent ?? ''),
        el.dataset.tip ?? '',
        el.getAttribute('aria-label') ?? '',
      ])
      .filter((text) => /\bAI\b|Gemini/.test(text)),
  )

test('the assistant pane is the only AI in Docs, and leads to the model settings', async () => {
  const launched = await launchShell({
    onboardingSeen: true,
    settings: { starPrompt: { resolved: true } },
    videoDir: 'ai-entries-hidden',
  })
  const { app, page } = launched
  try {
    await expect(page.locator('.quick-card').first()).toHaveText(/^Docs/)
    expect((await aiWords(page)).filter((text) => !text.includes('Google Gemini'))).toEqual([])

    await page.locator('.quick-card').first().click()
    const editor = await waitForPageWithUrl(app, '://docs/')
    await expect(editor.getByTestId('ribbon-dtmix-btn')).toBeVisible()
    for (const tab of await editor.locator('.ribbon-tab').all()) {
      await tab.click()
      expect(await aiWords(editor), (await tab.textContent()) ?? '').toEqual([])
    }

    const pane = editor.locator('.ai-panel')
    await expect(pane).toBeHidden()
    await editor.getByRole('button', { name: 'Expand the AI editing pane' }).click()
    await expect(pane.locator('.ai-panel-title')).toHaveText('AI Assistant')
    await editor.screenshot({ path: screenshotPath('ai-entries-hidden-pane') })

    // Settings list the AI pages only when the pane asks for them
    await pane.locator('.ai-model-chip').click()
    await editor.locator('.ai-model-manage').click()
    await expect(page.locator('.set-nav-item.active')).toHaveText('AI Model')
    await page.locator('.set-close').click()
    await page.getByRole('button', { name: 'Settings', exact: true }).click()
    await expect(page.locator('.set-nav-item')).toHaveText(['General', 'About'])
  } finally {
    await closeAndSaveVideo(launched, 'ai-entries-hidden')
  }
})
