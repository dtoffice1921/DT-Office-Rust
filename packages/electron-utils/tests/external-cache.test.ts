import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  utimesSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import {
  decodeOpenFilePath,
  exportNotesAttachmentToCache,
  externalCacheTarget,
  findCachedCopy,
  preserveTempOrCacheFile,
  resolveMissingDocFile,
} from '../src/external-cache'

// os.tmpdir() is itself a folder the cache treats as temporary (/var/folders, /tmp)
describe.skipIf(process.platform === 'win32')('external cache', () => {
  let root: string
  let userData: string
  let incoming: string

  const put = (dir: string, name: string, content: string): string => {
    const path = join(incoming, dir, name)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, content)
    return path
  }

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'external-cache-'))
    userData = join(root, 'user-data')
    incoming = join(root, 'incoming')
    mkdirSync(userData, { recursive: true })
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('keeps the edits made to a copy when the same attachment is opened again', () => {
    const source = put('mail', 'exam.docx', 'as sent')
    const copy = preserveTempOrCacheFile(source, userData)
    expect(copy).not.toBe(source)
    expect(basename(copy)).toBe('exam.docx')
    writeFileSync(copy, 'with my edits')

    expect(preserveTempOrCacheFile(source, userData)).toBe(copy)
    expect(readFileSync(copy, 'utf8')).toBe('with my edits')
  })

  it('gives another file of the same name its own copy', () => {
    const first = preserveTempOrCacheFile(put('a', 'exam.docx', 'grade 10'), userData)
    const second = preserveTempOrCacheFile(put('b', 'exam.docx', 'grade 11'), userData)
    expect(second).not.toBe(first)
    expect(readFileSync(first, 'utf8')).toBe('grade 10')
    expect(readFileSync(second, 'utf8')).toBe('grade 11')
  })

  it('sees new content behind the same path', () => {
    const source = put('a', 'exam.docx', 'draft')
    const first = preserveTempOrCacheFile(source, userData)
    writeFileSync(source, 'final version')
    const second = preserveTempOrCacheFile(source, userData)
    expect(second).not.toBe(first)
    expect(readFileSync(second, 'utf8')).toBe('final version')
  })

  it('opens a copy in place, even with user data in a temporary folder', () => {
    const copy = preserveTempOrCacheFile(put('a', 'exam.docx', 'x'), userData)
    expect(preserveTempOrCacheFile(copy, userData)).toBe(copy)
    expect(externalCacheTarget(copy, userData)).toBeNull()
  })

  it('names the copy before and after it is made, and once the source is gone', () => {
    const source = put('a', 'exam.docx', 'x')
    const target = externalCacheTarget(source, userData)
    expect(preserveTempOrCacheFile(source, userData)).toBe(target)
    rmSync(source)
    expect(externalCacheTarget(source, userData)).toBe(target)
    expect(preserveTempOrCacheFile(source, userData)).toBe(target)
  })

  it('leaves no partial copy behind', () => {
    const copy = preserveTempOrCacheFile(put('a', 'exam.docx', 'x'), userData)
    expect(existsSync(copy)).toBe(true)
    expect(findCachedCopy('exam.docx', userData)).toBe(copy)
  })

  it('finds copies older versions kept flat, and prefers the newest of a name', () => {
    const flat = join(userData, 'external-cache', 'exam.docx')
    mkdirSync(dirname(flat), { recursive: true })
    writeFileSync(flat, 'old')
    utimesSync(flat, new Date(1000), new Date(1000))
    expect(resolveMissingDocFile('/private/tmp/gone/exam.docx', userData)).toBe(flat)
    const newer = preserveTempOrCacheFile(put('a', 'exam.docx', 'new'), userData)
    expect(readFileSync(flat, 'utf8')).toBe('old')
    utimesSync(newer, new Date(5000), new Date(5000))
    expect(resolveMissingDocFile('/private/tmp/gone/exam.docx', userData)).toBe(newer)
  })

  it('keeps the name of a file that has %20 in it', () => {
    const literal = put('web', 'de%20thi.docx', 'x')
    expect(decodeOpenFilePath(literal)).toBe(literal)
    const url = pathToFileURL(literal).href
    expect(url).toContain('%2520')
    expect(decodeOpenFilePath(url)).toBe(literal)
    // decoding again, as every later step does, changes nothing
    expect(decodeOpenFilePath(decodeOpenFilePath(url))).toBe(literal)
    expect(basename(preserveTempOrCacheFile(literal, userData))).toBe('de%20thi.docx')
  })

  it('never swaps a missing document for another one of the same name', () => {
    preserveTempOrCacheFile(put('a', 'exam.docx', 'grade 10'), userData)
    expect(resolveMissingDocFile('/Volumes/USB/exam.docx', userData)).toBeNull()
    expect(preserveTempOrCacheFile('/Volumes/USB/exam.docx', userData)).toBe(
      '/Volumes/USB/exam.docx',
    )
  })

  it('keeps an attachment Notes.app exported the same way', () => {
    const exportAs = (content: string) => (_name: string, target: string) => {
      writeFileSync(target, content)
      return true
    }
    const first = exportNotesAttachmentToCache('note.docx', userData, exportAs('one'))
    writeFileSync(first!, 'edited')
    expect(exportNotesAttachmentToCache('note.docx', userData, exportAs('one'))).toBe(first)
    expect(readFileSync(first!, 'utf8')).toBe('edited')
    expect(exportNotesAttachmentToCache('note.docx', userData, () => false)).toBeNull()
  })
})
