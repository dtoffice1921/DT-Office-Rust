import { beforeAll, describe, expect, it, vi } from 'vitest'

import { workbookSaveRequestSchema, type WorkbookSaveRequest } from '../src/shared/desktop-api'
import { lineRuns } from '../src/renderer/edit-journal'
import { applyHyperlinkEdits } from '@dtoffice/xlsx-gateway/gateway/xlsx-hyperlinks'
import { applyStructuralOps } from '@dtoffice/xlsx-gateway/gateway/xlsx-structure'

/**
 * A list over its limit refuses the whole save and the crash-recovery copy with
 * it. Each request here is something a person can do in one session, sent the
 * way a save goes: through the preload's own check, then the main process schema.
 */
const main = vi.hoisted(() => ({
  api: undefined as unknown,
  receive: (_request: unknown): void => {},
}))

vi.mock('electron', () => ({
  contextBridge: {
    exposeInMainWorld: (name: string, api: unknown) => {
      if (name === 'desktopApi') main.api = api
    },
  },
  ipcRenderer: {
    invoke: async (_channel: string, request: unknown) => {
      main.receive(request)
      return { canceled: true }
    },
    on: () => {},
    send: () => {},
  },
  webFrame: {},
  webUtils: {},
}))

const base = {
  sessionId: '5d4f6f7a-1c2b-4e3d-9a8f-0b1c2d3e4f5a',
  mode: 'save',
  edits: [],
  structuralOps: [],
  chartEdits: [],
  visualEdits: [],
  visualAdditions: [],
  tableAdditions: [],
  pivotAdditions: [],
  sheetOps: [],
  sheetOrder: [],
  filterStates: [],
  hyperlinkEdits: [],
  cfStates: [],
  dvStates: [],
  pageSetupStates: [],
  noteStates: [],
  formulaValues: [],
  pivotCacheRefreshPaths: [],
  pivotRefreshUpdates: [],
  sheetProtections: [],
  sparklineAdditions: [],
  protectedRangeStates: [],
  redactionStates: null,
  slicerState: null,
  externalLinkOps: null,
  definedNamesState: null,
  themeState: null,
  workbookProtectionState: null,
}
const sheetId = 's1'
const area = (row: number) => ({ startRow: row, endRow: row, startColumn: 0, endColumn: 1 })
const many = <T>(count: number, of: (index: number) => T): T[] =>
  Array.from({ length: count }, (_unused, index) => of(index))
const anchor = {
  fromRow: 0,
  fromColumn: 0,
  fromRowOffset: 0,
  fromColumnOffset: 0,
  toRow: 4,
  toColumn: 2,
  toRowOffset: 0,
  toColumnOffset: 0,
}

async function save(change: object): Promise<void> {
  main.receive = (request) => void workbookSaveRequestSchema.parse(request)
  const api = main.api as { saveWorkbookEdits: (r: WorkbookSaveRequest) => Promise<unknown> }
  await api.saveWorkbookEdits({ ...base, ...change } as unknown as WorkbookSaveRequest)
}

beforeAll(async () => {
  vi.stubGlobal('window', { addEventListener: () => {} })
  await import('../src/preload/index')
})

describe('a large session still saves', () => {
  it.each([
    [
      'a pasted column of 3,000 links',
      {
        hyperlinkEdits: many(3000, (row) => ({ sheetId, row, column: 0, target: 'https://e.vn' })),
      },
    ],
    [
      'Merge Across on 3,000 rows',
      { structuralOps: many(3000, (row) => ({ sheetId, kind: 'merge-cells', range: area(row) })) },
    ],
    [
      '20,000 rows deleted at once',
      { structuralOps: [{ sheetId, kind: 'remove-rows', index: 5, count: 20_000 }] },
    ],
    [
      'a filter that hides 150,000 rows',
      {
        filterStates: [
          {
            sheetId,
            filter: { range: area(0), columns: [] },
            hiddenRows: many(150_000, (row) => row + 1),
            visibilityRange: area(0),
          },
        ],
      },
    ],
    [
      '60 pictures',
      {
        visualAdditions: many(60, () => ({
          sheetId,
          anchor,
          image: { mediaType: 'image/png', base64: 'AAAA' },
        })),
      },
    ],
    [
      '60 pictures in cells',
      {
        cellImageAdditions: many(60, (row) => ({
          sheetId,
          row,
          column: 0,
          mediaType: 'image/png',
          base64: 'AAAA',
        })),
      },
    ],
    [
      '600 conditional formats, one of them on 200 ranges',
      {
        cfStates: [
          {
            sheetId,
            rules: many(600, (rule) => ({
              ranges: many(rule === 0 ? 200 : 1, area),
              stopIfTrue: false,
              rule: { type: 'highlightCell' },
            })),
          },
        ],
      },
    ],
    [
      'a name changed in a file with 3,000 of them',
      {
        definedNamesState: {
          names: many(3000, (index) => ({ name: `n${index}`, formula: 'Sheet1!$A$1' })),
          preserveNames: [],
        },
      },
    ],
    [
      'a chart of the file turned into a pie',
      { chartEdits: [{ chartPath: 'xl/charts/chart1.xml', chartType: 'pie' }] },
    ],
  ])('%s', async (_what, change) => {
    await expect(save(change)).resolves.toBeUndefined()
  })
})

describe('a save whose only change is', () => {
  it.each([
    [
      'a picture in a cell',
      {
        cellImageAdditions: [
          { sheetId, row: 0, column: 0, mediaType: 'image/png', base64: 'AAAA' },
        ],
      },
    ],
    ['a broken external link', { externalLinkOps: { broken: [1], retargets: [] } }],
    [
      'the values of an external link',
      { formulaValues: [{ sheetId, row: 0, column: 0, value: 'x'.repeat(20_000) }] },
    ],
  ])('%s goes through', async (_what, change) => {
    await expect(save(change)).resolves.toBeUndefined()
  })

  it('nothing is refused', async () => {
    await expect(save({})).rejects.toThrow(/no changes to save/)
  })
})

describe('the writers behind them', () => {
  const sheet =
    '<worksheet><sheetData><row r="1"><c r="A1"/></row></sheetData>' +
    '<mergeCells count="2"><mergeCell ref="A1:B1"/><mergeCell ref="D1:E1"/></mergeCells></worksheet>'
  const range = (row: number, startColumn: number, endColumn: number) => ({
    startRow: row,
    endRow: row,
    startColumn,
    endColumn,
  })

  it('a run of merges and unmerges ends in one valid section', () => {
    const xml = applyStructuralOps(
      sheet,
      [
        { kind: 'merge-cells', range: range(0, 1, 2) }, // over A1:B1
        { kind: 'merge-cells', range: range(1, 0, 3) },
        { kind: 'unmerge-cells', range: range(0, 3, 4) },
        { kind: 'merge-cells', range: range(1, 0, 3) }, // there already
        { kind: 'insert-rows', index: 0, count: 1 },
        { kind: 'merge-cells', range: range(0, 0, 1) },
      ],
      'S',
    )
    expect(xml).toContain(
      '<mergeCells count="3"><mergeCell ref="B2:C2"/><mergeCell ref="A3:D3"/><mergeCell ref="A1:B1"/></mergeCells>',
    )
  })

  it('row sizes made one row at a time all land, on rows in the file or not', () => {
    const started = performance.now()
    const xml = applyStructuralOps(
      sheet,
      [
        ...many(20_000, (row) => ({
          kind: 'set-row-size' as const,
          start: row,
          end: row,
          size: 20 + (row % 2),
        })),
        { kind: 'set-rows-hidden', start: 1, end: 2, hidden: true },
      ],
      'S',
    )
    expect(xml).toContain('<row r="1" ht="20" customHeight="1"><c r="A1"/></row>')
    expect(xml).toContain('<row r="2" ht="21" customHeight="1" hidden="1"/><row r="3"')
    expect(xml.match(/<row /g)).toHaveLength(20_000)
    // one pass; a pass per row took minutes
    expect(performance.now() - started).toBeLessThan(5000)
  })

  it('removes the section with its last merge', () => {
    const xml = applyStructuralOps(
      sheet,
      [
        { kind: 'unmerge-cells', range: range(0, 0, 1) },
        { kind: 'unmerge-cells', range: range(0, 3, 4) },
      ],
      'S',
    )
    expect(xml).not.toContain('mergeCell')
  })

  it('links share no relationship and the last edit of a cell wins', () => {
    const patch = applyHyperlinkEdits(sheet, null, [
      ...many(200, (row) => ({ row, column: 0, target: `https://e.vn/${row}` })),
      { row: 0, column: 0, target: '#S!B2' },
      { row: 1, column: 0, target: null },
    ])
    expect(patch.worksheetXml.match(/<hyperlink /g)).toHaveLength(199)
    expect(patch.worksheetXml).toContain('<hyperlink ref="A1" location="S!B2"/>')
    expect(patch.worksheetXml).not.toContain('ref="A2"')
    expect(new Set(patch.relsXml!.match(/Id="rId\d+"/g)).size).toBe(198)
  })

  it('one size for a whole long sheet', () => {
    const started = performance.now()
    const xml = applyStructuralOps(
      sheet,
      [{ kind: 'set-row-size', start: 0, end: 299_999, size: 20 }],
      'S',
    )
    expect(xml.match(/<row /g)).toHaveLength(300_000)
    expect(performance.now() - started).toBeLessThan(5000)
  })
})

describe('sizes put back by an undo', () => {
  it('are joined into runs of equal lines', () => {
    const heights: Record<number, number | undefined> = { 2: 20, 3: 20, 4: 25, 6: 25, 7: 25 }
    expect([...lineRuns(0, 9, (line) => heights[line])]).toEqual([
      { start: 2, end: 3, value: 20 },
      { start: 4, end: 4, value: 25 },
      { start: 6, end: 7, value: 25 },
    ])
    expect([...lineRuns(5, 200_000, () => 20)]).toEqual([{ start: 5, end: 200_000, value: 20 }])
    expect([...lineRuns(0, 3, () => undefined)]).toEqual([])
  })
})
