import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { run } from './helpers'

const REPO = resolve(__dirname, '../../..')
const SHEETS = join(REPO, 'apps/sheets/native/xlsx-engine/tests/fixtures')
const DOC = join(__dirname, 'fixtures/legacy.doc')
const PPT = join(REPO, 'packages/file-parse/tests/fixtures/legacy-sample.ppt')

describe('older formats', () => {
  it.each(['cell-styles.xls', 'cross-sheet-references.ods'])('info reads %s', async (name) => {
    const r = await run(['info', join(SHEETS, name), '--json'])
    expect(r.code).toBe(0)
    const { sheets, path } = r.json().detail
    expect(sheets.length).toBeGreaterThan(0)
    expect(sheets[0]).toMatchObject({ name: expect.any(String), rows: expect.any(Number) })
    expect(path).toBe(join(SHEETS, name))
  })

  it.each([
    [['sheet', 'read', join(SHEETS, 'cell-styles.xls')], 'xlsx'],
    [['sheet', 'check', join(SHEETS, 'cross-sheet-references.ods')], 'xlsx'],
    [['docs', 'read', DOC], 'docx'],
    [['info', DOC], 'docx'],
    [['slides', 'read', PPT], 'pptx'],
  ])('%j says what to convert it to', async (argv, target) => {
    const r = await run([...argv, '--json'])
    expect(r.code).toBe(1)
    expect(r.json()).toMatchObject({ error: 'unsupported' })
    expect(r.json().suggestion).toContain(`--to ${target}`)
  })

  it('slides check points a deck to the audit', async () => {
    const deck = join(REPO, 'packages/pptx-engine/tests/fixtures/01_standard_business.pptx')
    const r = await run(['slides', 'check', deck, '--json'])
    expect(r.code).toBe(1)
    expect(r.json().suggestion).toContain('slides audit')
  })
})
