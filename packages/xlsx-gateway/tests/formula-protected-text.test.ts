import { describe, expect, it } from 'vitest'

import { offsetFormulaRefs, shiftFormulaRefs } from '../src/domain/formula-shift'
import { formulaReferencesSheet, renameSheetInFormula } from '../src/gateway/xlsx-sheets'
import {
  applyStructuralOps,
  formulaParts,
  translateSharedFormula,
  type StructuralOp,
} from '../src/gateway/xlsx-structure'

const INSERT_COLUMN: StructuralOp = { kind: 'insert-cols', index: 0, count: 1 }
const INSERT_ROW: StructuralOp = { kind: 'insert-rows', index: 0, count: 1 }

/** The formula after the structural edit, as the save writes it. */
function saved(formula: string, op: StructuralOp): string | undefined {
  const xml = applyStructuralOps(
    '<worksheet xmlns="x"><sheetData><row r="9"><c r="Z9">' +
      `<f>${formula}</f><v>1</v></c></row></sheetData></worksheet>`,
    [op],
    'Sheet1',
  )
  return /<f>(.*)<\/f>/.exec(xml)?.[1]
}

/** The formula after the same edit in the in-memory workbook. */
function live(formula: string, op: StructuralOp): string {
  const operation =
    op.kind === 'insert-cols'
      ? ({ op: 'insert_cols', column: 'A', count: 1 } as const)
      : ({ op: 'insert_rows', row: 1, count: 1 } as const)
  return shiftFormulaRefs(formula, operation as never, true, 'Sheet1').formula
}

describe('structural edits leave what only looks like a reference', () => {
  it.each([
    // a table column may be called Q1
    ['SUM(Table1[Q1],B2)', 'SUM(Table1[Q1],C2)', 'SUM(Table1[Q1],B3)'],
    ['Table1[@Q1]+B2', 'Table1[@Q1]+C2', 'Table1[@Q1]+B3'],
    [
      'SUM(Table1[[#Headers],[Q1]:[Q3]],B2)',
      'SUM(Table1[[#Headers],[Q1]:[Q3]],C2)',
      'SUM(Table1[[#Headers],[Q1]:[Q3]],B3)',
    ],
    // Sheet1 of another workbook is not this Sheet1
    ['[1]Sheet1!B2+B2', '[1]Sheet1!B2+C2', '[1]Sheet1!B2+B3'],
    ["'[1]Sheet1'!B2+B2", "'[1]Sheet1'!B2+C2", "'[1]Sheet1'!B2+B3"],
    // a quote in a sheet name does not open a string
    [`'a"b'!B2+B2`, `'a"b'!B2+C2`, `'a"b'!B2+B3`],
  ])('%s', (formula, afterColumn, afterRow) => {
    expect(saved(formula, INSERT_COLUMN)).toBe(afterColumn)
    expect(live(formula, INSERT_COLUMN)).toBe(afterColumn)
    expect(saved(formula, INSERT_ROW)).toBe(afterRow)
    expect(live(formula, INSERT_ROW)).toBe(afterRow)
  })

  it('moves both ends of a range that names its sheet twice', () => {
    expect(saved('SUM(Sheet1!B2:Sheet1!C3)', INSERT_COLUMN)).toBe('SUM(Sheet1!C2:Sheet1!D3)')
    expect(live('SUM(Sheet1!B2:Sheet1!C3)', INSERT_ROW)).toBe('SUM(Sheet1!B3:Sheet1!C4)')
  })

  it('leaves a reference over several sheets alone', () => {
    expect(saved('SUM(Sheet1:Sheet3!B2)', INSERT_COLUMN)).toBe('SUM(Sheet1:Sheet3!B2)')
  })

  it('writes no reference past the last row or column', () => {
    expect(saved('XFD1', INSERT_COLUMN)).toBe('#REF!')
    expect(saved('A1048576', INSERT_ROW)).toBe('#REF!')
    expect(saved('SUM(B5:B1048576)', INSERT_ROW)).toBe('SUM(B6:B1048576)')
    expect(saved('SUM(A:XFD)', INSERT_COLUMN)).toBe('SUM(B:XFD)')
  })
})

describe('copies of a formula', () => {
  it('keep table column names', () => {
    expect(translateSharedFormula('Table1[@Q1]*B2', 1, 1)).toBe('Table1[@Q1]*C3')
    expect(offsetFormulaRefs('Table1[@Q1]*B2', 1, 1)).toBe('Table1[@Q1]*C3')
  })
})

describe('renaming a sheet', () => {
  it('leaves a sheet of the same name in another workbook', () => {
    expect(renameSheetInFormula('[1]Data!A1+Data!A1', 'Data', 'Input')).toBe('[1]Data!A1+Input!A1')
    expect(formulaReferencesSheet('[1]Data!A1', 'Data')).toBe(false)
  })

  it('finds references after a sheet name with a quote', () => {
    expect(renameSheetInFormula(`'a"b'!A1+Data!A1`, 'Data', 'Input')).toBe(`'a"b'!A1+Input!A1`)
  })
})

describe('formulaParts', () => {
  it.each([
    'A1',
    'IF(A1="x ""B2"" y",Table1[[#This Row],[a\'[b]],"")',
    `'it''s "x" [1]'!A1&"[Q1]"`,
    '[1]Sheet1!A1+[2]!Name+Table1[Q1]',
    '"unclosed',
    'Table1[unclosed',
  ])('gives %s back when joined', (formula) => {
    expect(formulaParts(formula).join('')).toBe(formula)
  })
})
