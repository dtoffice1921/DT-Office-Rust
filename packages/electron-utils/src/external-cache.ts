import { execFileSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import {
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  readdirSync,
  readSync,
  renameSync,
  rmSync,
  statSync,
} from 'node:fs'
import { homedir } from 'node:os'
import { basename, dirname, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

/**
 * Files other apps hand over from a temp or cache folder (Mail, Notes, Gemini, a
 * browser) are opened as a copy in `<userData>/external-cache`, because the
 * sender purges its own. The copy is the document the user edits, so it is never
 * written over: it is kept at `<content hash>/<file name>`. The same attachment
 * opened again finds its copy, edits included; another file of the same name
 * gets a folder of its own. Copies older versions kept directly in the folder
 * stay valid and are still found by name.
 */

/**
 * Decode file paths coming from macOS open-file event, Finder, or external apps.
 * Handles file:// URIs, percent-encoded spaces (%20) and characters, and Unicode NFC normalization.
 * A path is decoded several times on its way to an editor, and downloads often
 * carry a literal `%20` in their name, so a file that exists as written keeps its name.
 */
export function decodeOpenFilePath(rawPath: string): string {
  if (!rawPath || typeof rawPath !== 'string') return ''
  let decoded = rawPath.trim()
  if (decoded.startsWith('file://')) {
    try {
      decoded = fileURLToPath(decoded)
    } catch {
      decoded = decoded.replace(/^file:\/\//, '')
    }
  }
  if (decoded.includes('%') && !existsSync(decoded)) {
    try {
      decoded = decodeURIComponent(decoded)
    } catch {
      // ignore malformed URI encoding errors
    }
  }
  const composed = decoded.normalize('NFC')
  // Linux and Windows tell the two spellings of an accent apart: keep the one on disk
  return composed !== decoded && !existsSync(composed) && existsSync(decoded) ? decoded : composed
}

/** Check if a file exists AND can actually be opened for reading (guards against macOS TCC EPERM) */
export function isReadableFile(filePath: string): boolean {
  if (!filePath || typeof filePath !== 'string') return false
  try {
    const fd = openSync(filePath, 'r')
    closeSync(fd)
    return true
  } catch {
    return false
  }
}

function hasControlOrSeparator(s: string): boolean {
  for (let i = 0; i < s.length; i++) {
    const code = s.charCodeAt(i)
    if (code < 0x20 || code === 0x7f || s[i] === '/' || s[i] === '\\') return true
  }
  return false
}

function isValidAppleNotesAttachmentName(fileName: string): boolean {
  if (!fileName || typeof fileName !== 'string') return false
  if (fileName.startsWith('-')) return false
  if (hasControlOrSeparator(fileName)) return false
  return fileName !== '.' && fileName !== '..'
}

export function isAppleNotesAttachmentPath(decodedPath: string): boolean {
  if (!decodedPath || typeof decodedPath !== 'string') return false
  const notesRoot = resolve(homedir(), 'Library', 'Group Containers', 'group.com.apple.notes')
  const resolved = resolve(decodedPath)
  const prefix = notesRoot.endsWith(sep) ? notesRoot : `${notesRoot}${sep}`
  return resolved.startsWith(prefix)
}

/**
 * On macOS, attachments inside Apple Notes (group.com.apple.notes) are protected by TCC.
 * Standard POSIX open throws EPERM, but AppleScript talking to Notes.app can export the
 * attachment into a readable destination.
 */
export function exportAttachmentFromAppleNotes(
  fileName: string,
  targetPath: string,
  execFn: typeof execFileSync = execFileSync,
): boolean {
  if (process.platform !== 'darwin' || !targetPath) return false
  if (!isValidAppleNotesAttachmentName(fileName)) return false
  try {
    try {
      rmSync(targetPath, { force: true })
    } catch {
      // ignore
    }
    const script = `
      on run argv
        set docName to item 1 of argv
        set destPath to item 2 of argv
        tell application "Notes"
          set atts to (every attachment whose name is docName)
          if (count of atts) is 0 then
            set atts to (every attachment whose name contains docName)
          end if
          if (count of atts) > 0 then
            set a to item 1 of atts
            save a in POSIX file destPath
            return "OK"
          end if
        end tell
        return "NOT_FOUND"
      end run
    `
    const result = String(
      execFn('osascript', ['-e', script, '--', fileName, targetPath], {
        encoding: 'utf-8',
        timeout: 5000,
        stdio: ['ignore', 'pipe', 'ignore'],
      }),
    ).trim()
    return result === 'OK' && isReadableFile(targetPath)
  } catch (err) {
    console.warn('[external-cache] Failed to export attachment from Apple Notes:', err)
    return false
  }
}

/** Check if a path is located in an ephemeral system temp or app cache folder */
export function isTemporaryOrCachePath(p: string): boolean {
  if (!p || typeof p !== 'string') return false
  const norm = p.replace(/\\/g, '/')
  return (
    norm.includes('/var/folders/') ||
    norm.includes('/private/var/folders/') ||
    norm.startsWith('/tmp/') ||
    norm.startsWith('/private/tmp/') ||
    norm.includes('/Library/Caches/') ||
    norm.includes('/AppData/Local/Temp/') ||
    norm.includes('/TemporaryItems/') ||
    norm.includes('group.com.apple.notes') ||
    norm.includes('/Library/Group Containers/')
  )
}

const cacheDirOf = (userDataDir: string): string => join(userDataDir, 'external-cache')

/** true for a copy this module keeps: a file the user never sees in a folder of theirs */
export function isInExternalCache(filePath: string, userDataDir: string): boolean {
  return resolve(filePath).startsWith(`${resolve(cacheDirOf(userDataDir))}${sep}`)
}

/** content hashes by path, valid while size and mtime stand (one open asks several times) */
const hashes = new Map<string, { size: number; mtimeMs: number; hash: string }>()
/** where a source went this session: it may be purged by the time it is asked for again */
const keptAs = new Map<string, string>()

function contentHash(filePath: string): string | null {
  try {
    const { size, mtimeMs } = statSync(filePath)
    const known = hashes.get(filePath)
    if (known && known.size === size && known.mtimeMs === mtimeMs) return known.hash
    const digest = createHash('sha256')
    const chunk = Buffer.allocUnsafe(1 << 20)
    const fd = openSync(filePath, 'r')
    try {
      for (let n = readSync(fd, chunk); n > 0; n = readSync(fd, chunk)) {
        digest.update(chunk.subarray(0, n))
      }
    } finally {
      closeSync(fd)
    }
    const hash = digest.digest('hex').slice(0, 16)
    hashes.set(filePath, { size, mtimeMs, hash })
    return hash
  } catch {
    return null
  }
}

/** The newest readable copy kept under this file name, whatever its content. */
export function findCachedCopy(fileName: string, userDataDir: string): string | null {
  const cacheDir = cacheDirOf(userDataDir)
  const name = basename(fileName).normalize('NFC')
  if (!name) return null
  const candidates = [join(cacheDir, name)]
  try {
    for (const entry of readdirSync(cacheDir, { withFileTypes: true })) {
      if (entry.isDirectory()) candidates.push(join(cacheDir, entry.name, name))
    }
  } catch {
    // no cache folder yet
  }
  let best: { path: string; mtimeMs: number } | null = null
  for (const path of candidates) {
    try {
      const stats = statSync(path)
      if (!stats.isFile() || (best && stats.mtimeMs <= best.mtimeMs)) continue
      if (isReadableFile(path)) best = { path, mtimeMs: stats.mtimeMs }
    } catch {
      // not in this folder
    }
  }
  return best?.path ?? null
}

/** Put `source` at its content-addressed place, unless a copy (maybe edited since) is there. */
function keepCopy(
  source: string,
  fileName: string,
  userDataDir: string,
  move = false,
): string | null {
  const hash = contentHash(source)
  if (!hash) return null
  const target = join(cacheDirOf(userDataDir), hash, fileName)
  if (!isReadableFile(target)) {
    mkdirSync(dirname(target), { recursive: true })
    if (move) renameSync(source, target)
    else {
      // under another name first: a copy cut short must not pass for the document
      const partial = join(dirname(target), `.${randomUUID()}.tmp`)
      try {
        copyFileSync(source, partial)
        renameSync(partial, target)
      } finally {
        rmSync(partial, { force: true })
      }
    }
  }
  return target
}

/** Have Notes.app write the attachment out, then keep it like any other copy. */
export function exportNotesAttachmentToCache(
  fileName: string,
  userDataDir: string,
  exportFn: (name: string, target: string) => boolean = exportAttachmentFromAppleNotes,
): string | null {
  const name = basename(fileName).normalize('NFC')
  const incoming = join(cacheDirOf(userDataDir), `.notes-${randomUUID()}`, name)
  try {
    mkdirSync(dirname(incoming), { recursive: true })
    return exportFn(name, incoming) ? keepCopy(incoming, name, userDataDir, true) : null
  } catch (err) {
    console.error('[external-cache] Apple Notes export attempt failed:', err)
    return null
  } finally {
    rmSync(dirname(incoming), { recursive: true, force: true })
  }
}

/**
 * Where `preserveTempOrCacheFile` keeps its copy of a temp/cache file; null for
 * a file it opens in place.
 */
export function externalCacheTarget(filePath: string, userDataDir: string): string | null {
  const decoded = decodeOpenFilePath(filePath)
  if (!decoded || isInExternalCache(decoded, userDataDir)) return null
  if (!isTemporaryOrCachePath(decoded) && !isAppleNotesAttachmentPath(decoded)) return null
  const fileName = basename(decoded).normalize('NFC')
  const hash = contentHash(decoded)
  if (hash) return join(cacheDirOf(userDataDir), hash, fileName)
  return keptAs.get(decoded) ?? findCachedCopy(fileName, userDataDir)
}

/**
 * Immediately copies an ephemeral temp/cache file (from Gemini, Notes, Mail, browser)
 * into persistent external-cache before the sending app purges its temp folder.
 */
export function preserveTempOrCacheFile(filePath: string, userDataDir?: string): string {
  if (!filePath) return filePath
  const decoded = decodeOpenFilePath(filePath)
  if (!decoded) return decoded

  const fileName = basename(decoded).normalize('NFC')
  const isAppleNotes = isAppleNotesAttachmentPath(decoded)
  const readable = isReadableFile(decoded)
  if (
    (process.env.DTOFFICE_SKIP_EXTERNAL_CACHE ?? process.env.GENOFFICE_SKIP_EXTERNAL_CACHE) ===
      '1' &&
    !isAppleNotes &&
    readable
  ) {
    return decoded
  }

  if (
    userDataDir &&
    (isTemporaryOrCachePath(decoded) || isAppleNotes) &&
    !isInExternalCache(decoded, userDataDir)
  ) {
    let kept: string | null = null
    if (readable) {
      try {
        kept = keepCopy(decoded, fileName, userDataDir)
      } catch (err) {
        console.error('[external-cache] Failed to preserve temp file:', err)
      }
    } else {
      // Apple Notes attachments (and unreadable container paths on macOS): ask Notes.app
      if (isAppleNotes) kept = exportNotesAttachmentToCache(fileName, userDataDir)
      kept ??= keptAs.get(decoded) ?? findCachedCopy(fileName, userDataDir)
    }
    if (kept && isReadableFile(kept)) {
      keptAs.set(decoded, kept)
      return kept
    }
  }

  // If already readable directly, return decoded
  if (readable) return decoded

  // If the path is unreadable or missing, check fallback locations by basename
  const fallback = resolveMissingDocFile(decoded, userDataDir)
  return fallback && isReadableFile(fallback) ? fallback : decoded
}

/**
 * Searches for a missing document by filename across external cache,
 * recent documents list, Downloads, Documents, and Desktop. Only for a file that
 * was handed over from a temp or cache folder: a document of the user's own that
 * is gone (moved, deleted, on an unplugged disk) is reported as missing, because
 * another file that merely has its name would be edited and saved in its place.
 */
export function resolveMissingDocFile(filePath: string, userDataDir?: string): string | null {
  const fileName = basename(filePath).normalize('NFC')
  if (!fileName) return null
  if (
    !isTemporaryOrCachePath(filePath) &&
    !(userDataDir && isInExternalCache(filePath, userDataDir))
  ) {
    return null
  }

  // 1. Check external-cache
  if (userDataDir) {
    const cached = findCachedCopy(fileName, userDataDir)
    if (cached) return cached

    // 2. Check recent.json where any real past location was recorded
    try {
      const recentPath = join(userDataDir, 'recent.json')
      if (isReadableFile(recentPath)) {
        const list = JSON.parse(readFileSync(recentPath, 'utf-8'))
        if (Array.isArray(list)) {
          for (const item of list) {
            if (
              typeof item === 'string' &&
              basename(item).normalize('NFC') === fileName &&
              !item.includes('group.com.apple.notes') &&
              isReadableFile(item)
            ) {
              return item
            }
          }
        }
      }
    } catch {
      // ignore json read errors
    }
  }

  // 3. Check standard user directories (Downloads, Documents, Desktop)
  const home = process.env.HOME || homedir()
  if (home) {
    const candidates = [
      join(home, 'Downloads', fileName),
      join(home, 'Documents', fileName),
      join(home, 'Desktop', fileName),
    ]
    for (const cand of candidates) {
      if (isReadableFile(cand)) return cand
    }
  }

  return null
}
