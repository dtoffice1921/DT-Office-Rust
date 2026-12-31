import { test, expect } from '@playwright/test'
import {
  launchShell,
  closeAndSaveVideo,
  freeMcpPort,
  postMcpRaw,
  readMcpToken,
  waitForMcpHealth,
} from './helpers'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { parseDocx } from '@dtoffice/docx-engine'
import { openPptx } from '@dtoffice/pptx-engine'
import JSZip from 'jszip'

/**
 * MCP headless generation against the real built app.
 *
 * The headless tools delegate to the bundled `dtoffice` CLI, which the app
 * spawns on its own Node runtime (ELECTRON_RUN_AS_NODE) — this is the only test
 * that exercises that spawn path end to end: the app has to locate and run the
 * CLI, and the produced files are reparsed with the real engines.
 */

test.describe('MCP headless generation', () => {
  test('spawns the bundled CLI to create docx/pptx/xlsx', async () => {
    test.setTimeout(120_000)
    const port = await freeMcpPort()
    const outDir = await mkdtemp(join(tmpdir(), 'genoffice-mcp-headless-'))
    const userDataDir = await mkdtemp(join(tmpdir(), 'genoffice-mcp-headless-userdata-'))
    // background generation must be ON to expose the create_* tools
    await writeFile(
      join(userDataDir, 'app-settings.json'),
      JSON.stringify({
        onboardingSeen: true,
        mcpEnabled: true,
        mcpPort: port,
        mcpBackground: true,
      }),
    )
    const launched = await launchShell({ videoDir: 'mcp-headless', userDataDir })
    try {
      await waitForMcpHealth(port)
      const token = await readMcpToken(userDataDir)
      const init = await postMcpRaw(
        port,
        null,
        {
          jsonrpc: '2.0',
          id: 1,
          method: 'initialize',
          params: {
            protocolVersion: '2024-11-05',
            capabilities: {},
            clientInfo: { name: 'e2e', version: '1.0' },
          },
        },
        token,
      )
      expect(init.body).toContain('"result"')
      const sessionId = String(init.headers['mcp-session-id'] ?? '')
      await postMcpRaw(
        port,
        sessionId,
        { jsonrpc: '2.0', method: 'notifications/initialized' },
        token,
      )

      const payloadOf = (body: string): Record<string, unknown> => {
        const dataLine = body.split('\n').find((l) => l.startsWith('data: ')) ?? ''
        const reply = JSON.parse(dataLine.slice(6)) as {
          result?: { isError?: boolean; content?: Array<{ text?: string }> }
        }
        const text = reply.result?.content?.[0]?.text ?? ''
        if (reply.result?.isError) throw new Error(text)
        return JSON.parse(text) as Record<string, unknown>
      }
      const call = async (name: string, args: Record<string, unknown>) =>
        payloadOf(
          (
            await postMcpRaw(
              port,
              sessionId,
              {
                jsonrpc: '2.0',
                id: Math.floor(Math.random() * 1e6),
                method: 'tools/call',
                params: { name, arguments: args },
              },
              token,
            )
          ).body,
        )

      // a folder DTOffice does not work in yet: the user is asked, and a no is final
      await launched.app.evaluate(({ dialog }) => {
        const state = { answer: 1, asked: [] as string[] }
        ;(globalThis as Record<string, unknown>).__folderAccess = state
        dialog.showMessageBox = (async (...args: unknown[]) => {
          state.asked.push((args.at(-1) as { message: string }).message)
          return { response: state.answer, checkboxChecked: false }
        }) as typeof dialog.showMessageBox
      })
      const deniedPath = join(outDir, 'denied', 'refused.docx')
      await expect(
        call('create_docx', { title: 'No', content: 'x', path: deniedPath }),
      ).rejects.toThrow(/outside DTOFFICE_ALLOWED_ROOTS/)
      expect(existsSync(deniedPath)).toBe(false)
      const asked = () =>
        launched.app.evaluate(
          () =>
            (globalThis as unknown as { __folderAccess: { asked: string[] } }).__folderAccess.asked,
        )
      expect(await asked()).toEqual([expect.stringContaining(join(outDir, 'denied'))])

      // a yes covers the folder for the calls that follow
      await launched.app.evaluate(() => {
        const state = globalThis as unknown as { __folderAccess: { answer: number } }
        state.__folderAccess.answer = 0
      })

      // create_docx → a real, reparsable .docx (reparse proves the CLI ran)
      const docxPath = join(outDir, 'headless.docx')
      const madeDoc = await call('create_docx', {
        title: 'Headless',
        content: '# Title\n\nBody paragraph.',
        path: docxPath,
      })
      expect(madeDoc.path).toBe(docxPath)
      const parsed = await parseDocx(new Uint8Array(await readFile(docxPath)))
      expect(parsed.blocks.filter((b) => !b.hidden)[0].type).toBe('heading')

      // read_docx reads it back through the CLI's docs reader
      const read = await call('read_docx', { path: docxPath })
      expect(String(read.text)).toContain('Title')
      expect(String(read.text)).toContain('Body paragraph')

      // create_pptx → a real 2-slide deck
      const pptxPath = join(outDir, 'headless.pptx')
      await call('create_pptx', {
        title: 'Deck',
        outline: '# One\n- a\n\n# Two\n- b',
        path: pptxPath,
      })
      const deck = await openPptx(new Uint8Array(await readFile(pptxPath)))
      expect(deck.deck.slides).toHaveLength(2)

      // create_xlsx → numeric cells survive the CLI's gateway write
      const xlsxPath = join(outDir, 'headless.xlsx')
      await call('create_xlsx', {
        title: 'Book',
        data: [
          ['Item', 'Qty'],
          ['Widget', 12],
        ],
        path: xlsxPath,
      })
      const zip = await JSZip.loadAsync(await readFile(xlsxPath))
      const sheetXml = await zip.file('xl/worksheets/sheet1.xml')!.async('string')
      expect(sheetXml).toContain('<v>12</v>')
      expect(await asked()).toHaveLength(2)
    } finally {
      await closeAndSaveVideo(launched, 'mcp-headless')
    }
  })
})
