import { Schema } from '@tiptap/pm/model'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { describe, expect, it } from 'vitest'
import { diffTabDecos } from '../src/renderer/editor/decoration-extensions'

const schema = new Schema({
  nodes: { doc: { content: 'p+' }, p: { content: 'text*' }, text: {} },
})
const para = (text: string) => schema.node('p', null, [schema.text(text)])
// two tab paragraphs: 'a\tb' at 0..5, 'c\td' at 5..10
const doc = schema.node('doc', null, [para('a\tb'), para('c\td')])

const paraDeco = (from: number) => Decoration.node(from, from + 5, { class: 'has-tab-stops' })
const tabDeco = (at: number, size: number) =>
  Decoration.inline(
    at,
    at + 1,
    { class: 'doc-tab', style: `tab-size:${size}px` },
    { wrap: undefined },
  )
const measured = (second = 48) => [paraDeco(0), tabDeco(2, 48), paraDeco(5), tabDeco(7, second)]

describe('diffTabDecos', () => {
  it('sees no change in a document with several tab paragraphs', () => {
    const set = DecorationSet.create(doc, measured())
    // the premise: the set does not list its decorations in document order
    expect(set.find().map((d) => d.from)).toEqual([0, 5, 2, 7])
    expect(diffTabDecos(set, measured())).toEqual({ remove: [], add: [] })
  })

  it('names only the tab that moved, and applying it gives the measured set', () => {
    const set = DecorationSet.create(doc, measured())
    const change = diffTabDecos(set, measured(60))!
    expect(change.remove.map((d) => d.from)).toEqual([7])
    expect(change.add.map((d) => d.from)).toEqual([7])
    const next = set.remove([...change.remove]).add(doc, [...change.add])
    expect(diffTabDecos(next, measured(60))).toEqual({ remove: [], add: [] })
  })

  it('adds and drops whole paragraphs', () => {
    const set = DecorationSet.create(doc, [paraDeco(0), tabDeco(2, 48)])
    expect(diffTabDecos(set, measured())!.add).toHaveLength(2)
    expect(diffTabDecos(set, [])!.remove).toHaveLength(2)
    expect(diffTabDecos(undefined, measured())!.add).toHaveLength(4)
  })

  it('asks for a rebuild when the set holds a decoration twice', () => {
    const set = DecorationSet.create(doc, [paraDeco(0), paraDeco(0)])
    expect(diffTabDecos(set, [paraDeco(0)])).toBeNull()
  })
})
