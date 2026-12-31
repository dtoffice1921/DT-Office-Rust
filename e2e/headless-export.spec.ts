import { test, expect } from '@playwright/test'
import { execFile } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

/**
 * `dtoffice convert` runs the app this way, and DT Show and the MCP tools rely on
 * it. The file being there is not enough: the run must also end by itself and say
 * so. Both cases below used to write their file and then hang on macOS:
 * - pptx to pdf destroyed the print window with its debugger attached;
 * - html to docx read a destroyed window's session, which put up an error box.
 */
const SHELL_DIR = resolve(__dirname, '../apps/shell')
const DECK = resolve(__dirname, '../packages/pptx-engine/tests/fixtures/01_standard_business.pptx')

let dir: string
test.beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'genoffice-e2e-headless-'))
})
test.afterEach(() => rmSync(dir, { recursive: true, force: true }))

async function exportFile(input: string, to: string): Promise<{ stdout: string; bytes: Buffer }> {
  const out = join(dir, `out.${to}`)
  const electron = createRequire(join(SHELL_DIR, 'package.json'))('electron') as unknown as string
  const { ELECTRON_RUN_AS_NODE: _electronRunAsNode, ...env } = process.env
  const args = [
    ...(process.platform === 'linux' ? ['--no-sandbox', '--disable-gpu'] : []),
    ...(process.platform === 'darwin' ? ['--use-mock-keychain'] : []),
    SHELL_DIR,
    ...['--headless-export', input, '--to', to, '--out', out, '--json'],
  ]
  const stdout = await new Promise<string>((done, reject) => {
    const options = { env: { ...env, DTOFFICE_USER_DATA: join(dir, 'user') }, timeout: 40_000 }
    execFile(electron, args, options, (error, text) =>
      error ? reject(new Error(`${error.message}\n${text}`)) : done(text),
    )
  })
  return { stdout, bytes: readFileSync(out) }
}

test('a headless slides export writes the PDF and reports success', async () => {
  test.setTimeout(60_000)
  const { stdout, bytes } = await exportFile(DECK, 'pdf')
  expect(stdout).toContain('"status":"ok"')
  expect(bytes.subarray(0, 5).toString()).toBe('%PDF-')
})

test('a headless HTML export writes the Word file and reports success', async () => {
  test.setTimeout(60_000)
  const page = join(dir, 'page.html')
  writeFileSync(page, '<!doctype html><meta charset="utf-8"><h1>Đề thi</h1><p>Câu 1</p>')
  const { stdout, bytes } = await exportFile(page, 'docx')
  expect(stdout).toContain('"status":"ok"')
  expect(bytes.subarray(0, 2).toString()).toBe('PK')
})
