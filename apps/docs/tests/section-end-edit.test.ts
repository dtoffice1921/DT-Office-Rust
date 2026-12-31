import { Editor } from '@tiptap/core'
import JSZip from 'jszip'
import { afterEach, describe, expect, it } from 'vitest'
import { parseDocx, readSections, saveDocx, type ParsedDocFull } from '@dtoffice/docx-engine'
import { buildDocx } from '../../../packages/docx-engine/tests/helpers/build-docx'
import { blocksToPmDoc, pmDocOptions, pmDocToSavePlan } from '../src/renderer/editor/convert'
import { editorExtensions } from '../src/renderer/editor/extensions'
import { formattingMarksPluginKey, sectionBreakMap } from '../src/renderer/editor/formatting-marks'
import { assignSections } from '../src/renderer/pagination-sections'
import type { BlockBox } from '../src/renderer/pagination-types'

/**
 * A section ends with the mark of its last paragraph. What the user splits off
 * or adds below the text of that paragraph is still in the section, as on screen.
 */

const text = (value: string) => `<w:p><w:r><w:t>${value}</w:t></w:r></w:p>`
const BREAK =
  '<w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720" w:header="360" w:footer="360" w:gutter="0"/><w:sectPrChange w:id="4" w:author="A"><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:sectPrChange></w:sectPr>'
const last = (value: string) =>
  `<w:p><w:pPr><w:jc w:val="center"/>${BREAK}</w:pPr><w:r><w:t>${value}</w:t></w:r></w:p>`

const editors: Editor[] = []
afterEach(() => editors.splice(0).forEach((e) => e.destroy()))

/** [text of the block, whether it holds the break], in the saved file */
async function saved(
  body: string,
  edit: (editor: Editor, parsed: ParsedDocFull) => void,
  breakCount = 1,
) {
  const parsed = (await parseDocx(await buildDocx({ bodyXml: body }))) as ParsedDocFull
  const editor = new Editor({
    element: document.createElement('div'),
    extensions: editorExtensions,
    content: blocksToPmDoc(parsed.blocks, readSections(parsed), pmDocOptions(parsed)) as never,
  })
  editors.push(editor)
  const breaks = sectionBreakMap(readSections(parsed))
  editor.view.dispatch(editor.state.tr.setMeta(formattingMarksPluginKey, { on: false, breaks }))
  edit(editor, parsed)
  const plan = pmDocToSavePlan(editor.getJSON() as never, parsed.blocks)
  const bytes = await saveDocx(parsed, plan.saveBlocks)
  const xml = await (await JSZip.loadAsync(bytes)).file('word/document.xml')!.async('string')
  expect(xml.split(BREAK).length - 1).toBe(breakCount)
  expect(new DOMParser().parseFromString(xml, 'application/xml').querySelector('parsererror')).toBe(
    null,
  )
  return ((await parseDocx(bytes)) as ParsedDocFull).blocks
    .filter((b) => !b.hidden)
    .map((b) => [
      b.type === 'table' ? 'table' : (b.runs ?? []).map((r) => r.text).join(''),
      b.originalXml!.includes(BREAK),
    ])
}

const caret = (editor: Editor, word: string, offset: number) => {
  let at = -1
  editor.state.doc.descendants((n, pos) => {
    if (n.isText && n.text!.includes(word)) at = pos + n.text!.indexOf(word) + offset
  })
  editor.commands.setTextSelection(at)
}
const press = (editor: Editor, key: string) => {
  const event = new KeyboardEvent('keydown', { key, cancelable: true })
  expect(editor.view.someProp('handleKeyDown', (f) => f(editor.view, event))).toBe(true)
}

const body = text('one') + last('closing') + text('next')

describe('an edit at the end of a section', () => {
  it('Enter keeps both halves before the break', async () => {
    const at = (offset: number) =>
      saved(body, (editor) => {
        caret(editor, 'closing', offset)
        press(editor, 'Enter')
      })
    expect(await at(3)).toEqual([
      ['one', false],
      ['clo', false],
      ['sing', true],
      ['next', false],
    ])
    expect(await at(0)).toEqual([
      ['one', false],
      ['', false],
      ['closing', true],
      ['next', false],
    ])
    expect(await at(7)).toEqual([
      ['one', false],
      ['closing', false],
      ['', true],
      ['next', false],
    ])
  })

  it('new paragraphs and a table below its text stay before the break', async () => {
    const insert = (content: unknown[]) =>
      saved(body, (editor) => {
        caret(editor, 'closing', 7)
        editor.commands.insertContentAt(editor.state.selection.$from.after(1), content as never)
      })
    const p = (value: string) => ({
      type: 'docParagraph',
      content: [{ type: 'text', text: value }],
    })
    const table = {
      type: 'docTable',
      content: [{ type: 'docTableRow', content: [{ type: 'docTableCell', content: [p('cell')] }] }],
    }
    expect(await insert([p('a'), p('b')])).toEqual([
      ['one', false],
      ['closing', false],
      ['a', false],
      ['b', true],
      ['next', false],
    ])
    expect(await insert([table])).toEqual([
      ['one', false],
      ['closing', false],
      ['table', false],
      ['', true],
      ['next', false],
    ])
  })

  it('leaves a break paragraph without text where it is', async () => {
    const empty = `<w:p><w:pPr>${BREAK}</w:pPr></w:p>`
    const blocks = await saved(text('one') + empty + text('next'), (editor) => {
      caret(editor, 'next', 0)
      press(editor, 'Enter')
    })
    expect(blocks.map(([, hasBreak]) => hasBreak)).toEqual([false, true, false, false])
  })

  it('shows a new block after such a paragraph in the next section', async () => {
    const parsed = (await parseDocx(
      await buildDocx({
        bodyXml: text('one') + `<w:p><w:pPr>${BREAK}</w:pPr></w:p>` + text('next'),
      }),
    )) as ParsedDocFull
    const block = (extra: Partial<BlockBox>) => ({ top: 0, height: 10, ...extra }) as BlockBox
    const blocks = [
      block({ docxIndex: 0 }),
      block({ sectionBreakBefore: 1 }),
      block({ docxIndex: 2 }),
    ]
    assignSections(blocks, readSections(parsed))
    expect(blocks.map((b) => b.section)).toEqual([0, 1, 1])
  })

  it('joining its last paragraph to the one above keeps the break', async () => {
    const joined = [
      ['oneclosing', true],
      ['next', false],
    ]
    const backspace = (editor: Editor) => {
      caret(editor, 'closing', 0)
      press(editor, 'Backspace')
    }
    expect(await saved(body, backspace)).toEqual(joined)
    expect(
      await saved(body, (editor) => {
        caret(editor, 'one', 3)
        press(editor, 'Delete')
      }),
    ).toEqual(joined)
    expect(
      await saved(body, (editor) => {
        caret(editor, 'one', 1)
        const { from } = editor.state.selection
        caret(editor, 'closing', 3)
        editor.commands.setTextSelection({ from, to: editor.state.selection.to })
        editor.commands.deleteSelection()
      }),
    ).toEqual([
      ['osing', true],
      ['next', false],
    ])
    // one undo step gives back both paragraphs, a redo the joined one
    const undone = await saved(body, (editor) => {
      const start = editor.getJSON()
      backspace(editor)
      editor.commands.undo()
      expect(editor.getJSON()).toEqual(start)
    })
    expect(undone).toEqual([
      ['one', false],
      ['closing', true],
      ['next', false],
    ])
    expect(
      await saved(body, (editor) => {
        backspace(editor)
        editor.commands.undo()
        editor.commands.redo()
      }),
    ).toEqual(joined)
  })

  it('joining the next paragraph to it keeps the section, its text included', async () => {
    const blocks = await saved(body, (editor) => {
      caret(editor, 'closing', 7)
      press(editor, 'Delete')
    })
    expect(blocks).toEqual([
      ['one', false],
      ['closingnext', true],
    ])
  })

  it('stays when the paragraph gets a format, a style, a heading level or a list', async () => {
    const edits: Array<(editor: Editor) => void> = [
      (e) => e.commands.updateAttributes('docParagraph', { align: 'right' }),
      (e) => e.commands.setNode('docHeading', { level: 2 }),
      (e) => e.commands.updateAttributes('docParagraph', { styleId: 'Quote' }),
      (e) => e.commands.setNode('docListItem', { listKind: 'bullet', numId: '1', ilvl: 0 }),
    ]
    for (const edit of edits) {
      const blocks = await saved(body, (editor) => {
        caret(editor, 'closing', 2)
        edit(editor)
      })
      expect(blocks).toEqual([
        ['one', false],
        ['closing', true],
        ['next', false],
      ])
    }
  })

  it('goes with its paragraph when the whole paragraph is deleted', async () => {
    const blocks = await saved(
      body,
      (editor) => {
        let at = -1
        editor.state.doc.forEach((n, pos) => {
          if (n.textContent === 'closing') at = pos
        })
        editor.view.dispatch(editor.state.tr.delete(at, at + 9))
      },
      0,
    )
    expect(blocks).toEqual([
      ['one', false],
      ['next', false],
    ])
  })
})
