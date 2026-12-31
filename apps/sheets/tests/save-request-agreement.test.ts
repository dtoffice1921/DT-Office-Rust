import { beforeAll, expect, it, vi } from 'vitest'

import { workbookSaveRequestSchema, type WorkbookSaveRequest } from '../src/shared/desktop-api'

/**
 * A save is checked twice: by hand in the preload, then by the main process
 * schema. What the schema takes and the preload refuses cannot be saved at all
 * (pie charts, six pivot summaries and pattern fills shipped that way), so
 * the values here are made from the schema itself: every enum member, both
 * booleans, null, and each optional field alone and together with the others.
 */
const main = vi.hoisted(() => ({ api: undefined as unknown }))

vi.mock('electron', () => ({
  contextBridge: {
    exposeInMainWorld: (name: string, api: unknown) => {
      if (name === 'desktopApi') main.api = api
    },
  },
  ipcRenderer: { invoke: async () => ({ canceled: true }), on: () => {}, send: () => {} },
  webFrame: {},
  webUtils: {},
}))

beforeAll(async () => {
  vi.stubGlobal('window', { addEventListener: () => {} })
  await import('../src/preload/index')
})

interface Schema {
  safeParse(value: unknown): { success: boolean }
  _zod: { def: Definition }
}
interface Definition {
  type: string
  innerType: Schema
  element: Schema
  valueType: Schema
  in: Schema
  options: Schema[]
  items: Schema[]
  values: unknown[]
  entries: Record<string, unknown>
  shape: Record<string, Schema>
}

const STRINGS = [
  's',
  '#AABBCC',
  'A1',
  'A1:B2',
  'S!A1:B2',
  '1:2',
  'xl/charts/chart1.xml',
  'xl/drawings/drawing1.xml',
  'xl/pivotTables/p1.xml',
  'TableStyleLight1',
  'AAAA',
]
const NUMBERS = [1, 0, 2, 0.5, 5, 100]
const accepts = (schema: Schema, value: unknown): boolean => schema.safeParse(value).success

/** values the schema takes: a plain one first, then one per choice it offers */
function valuesOf(schema: Schema): unknown[] {
  const def = schema._zod.def
  switch (def.type) {
    case 'optional':
      return [...valuesOf(def.innerType), undefined]
    case 'default':
      return valuesOf(def.innerType)
    case 'nullable':
      return [...valuesOf(def.innerType), null]
    case 'boolean':
      return [true, false]
    case 'null':
      return [null]
    case 'literal':
      return def.values
    case 'enum':
      return Object.values(def.entries)
    case 'union':
      return def.options.flatMap(valuesOf)
    case 'string':
      return STRINGS.filter((value) => accepts(schema, value)).slice(0, 1)
    case 'number':
      return NUMBERS.filter((value) => accepts(schema, value)).slice(0, 2)
    case 'unknown':
      return ['x']
    case 'record':
      return [{ '1': valuesOf(def.valueType)[0] }]
    case 'tuple':
      return [def.items.map((item) => valuesOf(item)[0])]
    case 'pipe':
      return valuesOf(def.in)
    case 'array':
      return valuesOf(def.element)
        .filter((value) => value !== undefined)
        .flatMap((value) => [[value], [value, value]])
        .filter((value) => accepts(schema, value))
        .filter((value, index, all) => index === 0 || all[index - 1]?.[0] !== value[0])
    case 'object': {
      const fields = Object.entries(def.shape).map(
        ([key, field]) => [key, field, valuesOf(field)] as const,
      )
      const pick = (chosen: typeof fields) =>
        Object.fromEntries(chosen.map(([key, , values]) => [key, values[0]]))
      const required = pick(fields.filter(([, field]) => !accepts(field, undefined)))
      const every = pick(fields)
      const variants = fields.flatMap(([key, , values]) =>
        values
          .filter((value) => value !== undefined)
          .flatMap((value) => [
            { ...required, [key]: value },
            { ...every, [key]: value },
          ]),
      )
      return [required, every, ...variants].filter((value) => accepts(schema, value))
    }
    default:
      throw new Error(`no sample values for a ${def.type} schema`)
  }
}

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
  sheetOrder: ['s'],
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

/** ranges that end before they start, and changes that change nothing: never sent */
const meaningless = (message: string, value: unknown): boolean =>
  message === 'Invalid workbook cell area.' || /^\{\}$|"style":\{\}/.test(JSON.stringify(value))

it('the preload takes every save the main process takes', async () => {
  const api = main.api as { saveWorkbookEdits: (r: WorkbookSaveRequest) => Promise<unknown> }
  const { shape } = (workbookSaveRequestSchema as unknown as Schema)._zod.def
  const refused: string[] = []
  let sent = 0
  for (const [key, schema] of Object.entries(shape)) {
    if (!(key in base) && key !== 'cellImageAdditions' && key !== 'tableEdits') continue
    if (key === 'sessionId' || key === 'mode') continue
    for (const value of valuesOf(schema)) {
      const request = { ...base, [key]: value }
      if (!accepts(workbookSaveRequestSchema as unknown as Schema, request)) continue
      sent += 1
      try {
        await api.saveWorkbookEdits(request as unknown as WorkbookSaveRequest)
      } catch (error) {
        const { message } = error as Error
        if (!meaningless(message, value))
          refused.push(`${key}: ${message} ${JSON.stringify(value)}`)
      }
    }
  }
  expect(refused.slice(0, 5)).toEqual([])
  expect(sent).toBeGreaterThan(5000)
}, 60_000)
