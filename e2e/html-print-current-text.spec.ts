import { mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test, expect, type ElectronApplication } from '@playwright/test'
import { HTML_CHANNELS } from '../apps/html/src/shared/ipc'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl } from './helpers'

/** Keeps the page the editor hands to the PDF writer instead of writing a file. */
async function recordExports(app: ElectronApplication): Promise<() => Promise<string[]>> {
  await app.evaluate(({ ipcMain }, channel) => {
    const pages: string[] = []
    ;(globalThis as unknown as { exportedPages: string[] }).exportedPages = pages
    ipcMain.removeHandler(channel)
    ipcMain.handle(channel, (_event, request: { html: string }) => {
      pages.push(request.html)
      return { ok: true, path: '/dev/null' }
    })
  }, HTML_CHANNELS.exportPdf)
  return () =>
    app.evaluate(() => (globalThis as unknown as { exportedPages: string[] }).exportedPages)
}

const requestPdf = (app: ElectronApplication) =>
  app.evaluate(({ webContents }, channel) => {
    webContents
      .getAllWebContents()
      .find((wc) => wc.getURL().includes('://html/'))!
      .send(channel, 'pdf')
  }, HTML_CHANNELS.exportRequest)

test('a PDF export takes the text as typed, also from the source view', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'genoffice-html-'))
  const htmlPath = join(dir, 'page.html')
  // like a chart: it draws once, at the size it has when it loads
  await writeFile(
    htmlPath,
    '<!doctype html><html><body><p id="w"></p><script>document.getElementById("w").textContent="wide "+(innerWidth>300)</script>\n</body></html>',
  )
  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'html-print-current-text',
    openFile: htmlPath,
  })
  const { app } = launched
  try {
    const editor = await waitForPageWithUrl(app, '://html/')
    await expect(editor.frameLocator('.preview-frame').locator('#w')).toHaveText('wide true')
    const exported = await recordExports(app)

    await editor.locator('.rb-view', { hasText: /Source/ }).click()
    await expect(editor.locator('.pane-preview')).toBeHidden()
    const content = editor.locator('.source-editor .cm-content')
    await content.click()
    await editor.keyboard.press('ControlOrMeta+End')
    await editor.keyboard.type('<p>last words</p>')
    await requestPdf(app)

    await expect.poll(async () => (await exported()).length, { timeout: 15_000 }).toBe(1)
    const [page] = await exported()
    expect(page).toContain('last words')
    expect(page).toContain('wide true')
    // the source view is back as it was
    await expect(editor.locator('.pane-preview')).toBeHidden()
    await expect(content).toBeVisible()
  } finally {
    await closeAndSaveVideo(launched, 'html-print-current-text')
  }
})

test('a PDF export has what web components draw', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'genoffice-html-'))
  const htmlPath = join(dir, 'card.html')
  await writeFile(
    htmlPath,
    `<!doctype html><html><body><x-card>slotted</x-card><script>
      customElements.define('x-card', class extends HTMLElement {
        connectedCallback() {
          this.attachShadow({ mode: 'open' }).innerHTML =
            '<style>p { color: rgb(1, 2, 3) }</style><p>drawn by a component: <slot></slot></p>'
        }
      })
    </script></body></html>`,
  )
  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'html-print-components',
    openFile: htmlPath,
  })
  const { app } = launched
  try {
    const editor = await waitForPageWithUrl(app, '://html/')
    await expect(editor.frameLocator('.preview-frame').locator('x-card p')).toBeVisible()
    const exported = await recordExports(app)
    await requestPdf(app)
    await expect.poll(async () => (await exported()).length, { timeout: 15_000 }).toBe(1)

    const copy = join(dir, 'copy.html')
    await writeFile(copy, (await exported())[0]!)
    // the print window runs no script, so the component must be there without one
    const shown = await app.evaluate(async ({ BrowserWindow }, path) => {
      const win = new BrowserWindow({ show: false, webPreferences: { sandbox: true } })
      await win.loadFile(path)
      const text = await win.webContents.executeJavaScript(
        `(() => { const p = document.querySelector('x-card').shadowRoot?.querySelector('p');
          return p && [p.textContent, getComputedStyle(p).color, document.scripts.length] })()`,
      )
      win.destroy()
      return text as unknown
    }, copy)
    expect(shown).toEqual(['drawn by a component: ', 'rgb(1, 2, 3)', 0])
  } finally {
    await closeAndSaveVideo(launched, 'html-print-components')
  }
})
