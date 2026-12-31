import { afterEach, describe, expect, it, vi } from 'vitest'
import { act, createElement, type ReactElement } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { Editor } from '@tiptap/core'
import { AI_ENTRY_POINTS_VISIBLE } from '@dtoffice/i18n'
import { EditorContextMenu } from '../src/renderer/components/ContextMenu'
import { Ribbon } from '../src/renderer/components/Ribbon'
import { computeFormatState } from '../src/renderer/components/ribbon-format-state'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { LocaleProvider, setModuleLang } from '../src/renderer/i18n/locale'
import { ribbonProps } from './helpers/ribbon-props'

/** The shipped state: the pane's rail is the only way in, no ribbon tab or menu names AI. */

Object.assign(window, { desktop: { onLanguageChanged: () => () => undefined } })
setModuleLang('en')

let root: Root | null = null
let editor: Editor | null = null

function mount(build: (editor: Editor) => ReactElement): HTMLElement {
  editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: {
      type: 'doc',
      content: [{ type: 'docParagraph', content: [{ type: 'text', text: 'Quarterly notes' }] }],
    },
  })
  const container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
  const children = build(editor)
  act(() => root!.render(createElement(LocaleProvider, { initial: 'en', children })))
  return container
}

/** visible words and tips, as a reader meets them */
const wordsOf = (container: HTMLElement): string =>
  [...container.querySelectorAll<HTMLElement>('*')]
    .flatMap((el) => [
      ...[...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent ?? ''),
      el.dataset.tip ?? '',
      el.getAttribute('aria-label') ?? '',
    ])
    .join('\n')

afterEach(() => {
  act(() => root?.unmount())
  editor?.destroy()
  document.body.replaceChildren()
})

describe('with the AI entries hidden', () => {
  it('is the default', () => expect(AI_ENTRY_POINTS_VISIBLE).toBe(false))

  it('names AI on no ribbon tab and not in the File menu', () => {
    const container = mount((ed) =>
      createElement(Ribbon, ribbonProps(ed, computeFormatState(ed)) as never),
    )
    const tabs = container.querySelectorAll<HTMLButtonElement>('.ribbon-tab')
    expect(tabs.length).toBeGreaterThan(5)
    for (const tab of tabs) {
      act(() => tab.click())
      expect(wordsOf(container), tab.textContent ?? '').not.toMatch(/\bAI\b/)
    }
  })

  it('offers DT Mix beside MathType on Home and Insert', () => {
    const onOpenInDtMix = vi.fn()
    const container = mount((ed) =>
      createElement(Ribbon, { ...ribbonProps(ed, computeFormatState(ed)), onOpenInDtMix } as never),
    )
    const home = container.querySelector<HTMLButtonElement>('[data-testid="ribbon-dtmix-btn"]')!
    const mathType = container.querySelector('[data-testid="ribbon-mathtype-btn"]')!
    expect(mathType.compareDocumentPosition(home)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
    act(() => home.click())
    expect(onOpenInDtMix).toHaveBeenCalledTimes(1)

    const insert = [...container.querySelectorAll<HTMLButtonElement>('.ribbon-tab')].find(
      (b) => b.textContent === 'Insert',
    )!
    act(() => insert.click())
    act(() =>
      container.querySelector<HTMLButtonElement>('[data-testid="insert-dtmix-btn"]')!.click(),
    )
    expect(onOpenInDtMix).toHaveBeenCalledTimes(2)
  })

  it('keeps the context menu to editing, but still shows withheld words again', () => {
    const noop = () => {}
    const menu = (ed: Editor) =>
      createElement(EditorContextMenu, {
        editor: ed,
        menu: { x: 1, y: 1 },
        onClose: noop,
        onFontDialog: noop,
        onParagraphDialog: noop,
        onLink: noop,
        onNewComment: noop,
        onViewImage: noop,
        onSaveImageAs: noop,
        onAiPreset: noop,
        onUnredact: noop,
      } as never)
    const labels = (container: HTMLElement) =>
      [...container.querySelectorAll('.ctx-label')].map((el) => el.textContent)
    const plain = labels(
      mount((ed) => (ed.commands.setTextSelection({ from: 1, to: 5 }), menu(ed))),
    )
    expect(plain).toContain('Cut')
    expect(plain.join('\n')).not.toMatch(/\bAI\b|Synonyms|Translate/)
    act(() => root!.unmount())

    const marked = labels(
      mount((ed) => {
        ed.chain().setTextSelection({ from: 1, to: 5 }).setRedaction('name').run()
        return menu(ed)
      }),
    )
    expect(marked).toContain('Show the selection to AI again')
  })
})
