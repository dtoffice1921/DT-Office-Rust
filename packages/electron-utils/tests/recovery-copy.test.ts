import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import {
  adoptMovedRecoveryCopy,
  exportRecoveries,
  listUnclaimedRecoveries,
  recoveryCopyDiskNewer,
  recoveryCopyName,
  removeRecoveryCopy,
  stampRecoveryCopy,
} from '../src/recovery-copy'

describe('recoveryCopyDiskNewer', () => {
  it('is false when the recovery copy postdates the original (plain crash)', () => {
    expect(recoveryCopyDiskNewer(2_000, 1_000)).toBe(false)
  })

  it('is true when the original was modified after the copy was written', () => {
    expect(recoveryCopyDiskNewer(1_000, 2_000)).toBe(true)
  })

  it('treats equal timestamps as disk-newer so the user still sees the warning', () => {
    expect(recoveryCopyDiskNewer(1_000, 1_000)).toBe(true)
  })
})

describe('copies of a document that moved', () => {
  let root: string
  let autosave: string
  const copyOf = (path: string) => join(autosave, recoveryCopyName(path, '.docx'))
  const autosaved = (path: string, content: string): string => {
    writeFileSync(copyOf(path), content)
    stampRecoveryCopy(copyOf(path), path)
    return copyOf(path)
  }

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'recovery-copy-'))
    autosave = join(root, 'docs-autosave')
    mkdirSync(autosave)
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('finds the copy again after a rename', () => {
    const before = join(root, 'exam.docx')
    const after = join(root, 'exam final.docx')
    writeFileSync(before, 'saved')
    const copy = autosaved(before, 'unsaved')
    renameSync(before, after)

    expect(adoptMovedRecoveryCopy(autosave, copyOf(after), after)).toBe(true)
    expect(readFileSync(copyOf(after), 'utf8')).toBe('unsaved')
    expect(existsSync(copy)).toBe(false)
  })

  it('does not hand the copy to another file at the old or a new path', () => {
    const path = join(root, 'exam.docx')
    writeFileSync(path, 'saved')
    const copy = autosaved(path, 'unsaved')
    const other = join(root, 'other.docx')
    writeFileSync(other, 'saved')
    expect(adoptMovedRecoveryCopy(autosave, copyOf(other), other)).toBe(false)
    expect(readFileSync(copy, 'utf8')).toBe('unsaved')
  })

  it('never replaces the copy a document already has', () => {
    const path = join(root, 'exam.docx')
    writeFileSync(path, 'saved')
    autosaved(path, 'unsaved')
    expect(adoptMovedRecoveryCopy(autosave, copyOf(path), path)).toBe(false)
  })

  it('removes the stamp with the copy', () => {
    const path = join(root, 'exam.docx')
    writeFileSync(path, 'saved')
    removeRecoveryCopy(autosaved(path, 'unsaved'))
    expect(readdirSync(autosave)).toEqual([])
  })

  it('lists only copies no open will offer, and names old ones from known paths', () => {
    const here = join(root, 'here.docx')
    writeFileSync(here, 'saved')
    autosaved(here, 'offered on open')
    const gone = join(root, 'gone.docx')
    autosaved(gone, 'a')
    const known = join(root, 'known.docx')
    writeFileSync(copyOf(known), 'b')
    writeFileSync(copyOf(join(root, 'unknown.docx')), 'c')
    writeFileSync(join(autosave, `${recoveryCopyName(gone, '.docx')}.1.tmp`), 'not a copy')

    const found = listUnclaimedRecoveries([autosave, join(root, 'missing')], [known])
    expect(found.map((r) => r.originalPath).sort()).toEqual([gone, known, null].sort())
  })

  it('exports under readable names, twice without duplicates, and keeps the copies', () => {
    const gone = join(root, 'Đề 101.docx')
    const copy = autosaved(gone, 'unsaved')
    const target = join(root, 'Recovered')
    const recoveries = listUnclaimedRecoveries([autosave], [])
    const [file] = exportRecoveries(recoveries, target, 'Untitled')
    expect(basename(file!)).toMatch(/^Đề 101 \(\d{4}-\d\d-\d\d \d\d\.\d\d\)\.docx$/)
    expect(readFileSync(file!, 'utf8')).toBe('unsaved')
    expect(exportRecoveries(recoveries, target, 'Untitled')).toEqual([file])
    expect(readdirSync(target)).toHaveLength(1)
    expect(existsSync(copy)).toBe(true)

    writeFileSync(file!, 'edited since')
    expect(exportRecoveries(recoveries, target, 'Untitled')).not.toEqual([file])
    expect(readFileSync(file!, 'utf8')).toBe('edited since')
  })
})
