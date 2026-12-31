// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, createElement } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { Pdf2wModule } from '../src/renderer/src/Pdf2wModule'
import type { Pdf2wOpenRequest } from '../src/shared/home-api'

/** "Chuyển pdf sang word bằng AI Assistant" in a PDF tab: its file arrives here already chosen. */

let root: Root
let container: HTMLDivElement
const taken = vi.fn()
const saveDocx = vi.fn(async () => ({ ok: true, path: '/out.docx' }))
const analyze = vi.fn()
let hasApiKey = true

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  hasApiKey = true
  taken.mockClear()
  analyze.mockReset()
  window.aiOffice = {
    pdf2wGetConfig: async () => ({
      hasApiKey,
      models: ['m'],
      selectedModel: 'm',
      defaultModel: 'm',
    }),
    pdf2wListChatSessions: async () => [],
    pdf2wListRecentPdfs: async () => [],
    pdf2wAnalyzePdf: analyze,
    pdf2wSaveDocx: saveDocx,
    getDefaultSaveDir: async () => '/Users/me/Documents',
    onAiSettingsChanged: () => () => {},
    onPdf2wProgress: () => () => {},
  } as unknown as Window['aiOffice']
  container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
})
afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

const show = (openRequest: Pdf2wOpenRequest | null) =>
  act(async () =>
    root.render(
      createElement(Pdf2wModule, {
        onOpenDocxPath: vi.fn(),
        onRevealPath: vi.fn(),
        onOpenAiSettings: vi.fn(),
        openRequest,
        onOpenRequestTaken: taken,
      }),
    ),
  )
const engine = () =>
  [...container.querySelectorAll<HTMLInputElement>('input[name=pdfEngineMode]')].map(
    (input) => input.checked,
  )
const convert = () =>
  act(async () => {
    ;[...container.querySelectorAll('button')]
      .find((button) => /^✨ .*SANG WORD/.test(button.textContent ?? ''))!
      .click()
  })

describe('Pdf2w opened from a PDF tab', () => {
  it('loads the file, picks the AI engine and reports the request as taken', async () => {
    await show({ path: '/Users/me/Đề thi/de-1.pdf', saveBeside: true })
    expect(container.textContent).toContain('de-1.pdf')
    expect(container.querySelector<HTMLInputElement>('input[value=de-1_Word]')).not.toBeNull()
    expect(engine()).toEqual([false, true])
    expect(taken).toHaveBeenCalledTimes(1)
  })

  it('writes beside the PDF, but to the default folder when the PDF sits in a cache', async () => {
    const savedIn = async (request: Pdf2wOpenRequest) => {
      saveDocx.mockClear()
      await show(request)
      await act(async () =>
        [...container.querySelectorAll('button')]
          .find((button) => button.textContent?.includes('đoạn chat sang Word'))!
          .click(),
      )
      await convert()
      await vi.waitFor(() => expect(saveDocx).toHaveBeenCalledTimes(1))
      await act(async () => {})
      return (saveDocx.mock.calls[0] as unknown as [{ preferredDir?: string }])[0].preferredDir
    }
    expect(await savedIn({ path: '/Users/me/Đề thi/de-1.pdf', saveBeside: true })).toBe(
      '/Users/me/Đề thi',
    )
    expect(await savedIn({ path: '/cache/abc/mail.pdf', saveBeside: false })).toBeUndefined()
  })

  it('stays on the local engine when no key is set', async () => {
    hasApiKey = false
    await show({ path: '/Users/me/de-1.pdf', saveBeside: true })
    expect(container.textContent).toContain('de-1.pdf')
    expect(engine()).toEqual([true, false])
  })

  it('does not replace the file of a running conversion until it ends', async () => {
    let finish!: (value: unknown) => void
    analyze.mockReturnValue(new Promise((resolve) => (finish = resolve)))
    await show({ path: '/Users/me/first.pdf', saveBeside: true })
    await convert()
    expect(analyze).toHaveBeenCalledTimes(1)
    await show({ path: '/Users/me/second.pdf', saveBeside: true })
    expect(container.textContent).not.toContain('second.pdf')
    await act(async () => finish({ ok: false, error: 'stopped' }))
    expect(container.textContent).toContain('second.pdf')
  })
})
