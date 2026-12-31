import { createHash } from 'node:crypto'
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  utimesSync,
  writeFileSync,
} from 'node:fs'
import { basename, extname, join } from 'node:path'

/**
 * A crash-recovery copy is offered whenever it still exists on open: a newer
 * original is not proof the copy is obsolete (the file may have been edited
 * elsewhere after the crash), it only changes the prompt wording.
 */
export function recoveryCopyDiskNewer(copyMtimeMs: number, originalMtimeMs: number): boolean {
  return originalMtimeMs >= copyMtimeMs
}

/** Name of the recovery copy of `filePath` inside its editor's autosave folder. */
export function recoveryCopyName(filePath: string, ext: string): string {
  return `${recoveryKey(filePath)}${ext}`
}

const recoveryKey = (filePath: string): string =>
  createHash('sha1').update(filePath).digest('hex').slice(0, 16)

const COPY_NAME = /^([0-9a-f]{16})\.(?:docx|xlsx|pptx)$/

/**
 * What a copy belongs to, kept beside it. The copy's own name only holds a hash
 * of the path, so once the document was renamed or moved nothing led back to it.
 */
interface RecoveryStamp {
  path: string
  /** the document's file on disk, which a rename or move keeps; null when unknown */
  file: string | null
}

const stampPathOf = (copyPath: string): string => `${copyPath}.json`

function fileIdentity(path: string): string | null {
  try {
    const stats = statSync(path, { bigint: true })
    // not st_dev: macOS hands volumes new device numbers after a restart
    return stats.ino === 0n ? null : `${stats.ino}:${stats.birthtimeNs}`
  } catch {
    return null
  }
}

function readStamp(copyPath: string): RecoveryStamp | null {
  try {
    const raw = JSON.parse(readFileSync(stampPathOf(copyPath), 'utf8')) as Partial<RecoveryStamp>
    if (typeof raw.path !== 'string') return null
    return { path: raw.path, file: typeof raw.file === 'string' ? raw.file : null }
  } catch {
    return null
  }
}

/** Call after writing a copy. Best effort: the copy is good without its stamp. */
export function stampRecoveryCopy(copyPath: string, filePath: string): void {
  const stamp: RecoveryStamp = { path: filePath, file: fileIdentity(filePath) }
  try {
    writeFileSync(stampPathOf(copyPath), JSON.stringify(stamp))
  } catch (err) {
    console.warn('[recovery] stamp write failed:', err)
  }
}

/** Remove a copy and its stamp (the document was saved, or its changes discarded). */
export function removeRecoveryCopy(copyPath: string): void {
  for (const path of [copyPath, stampPathOf(copyPath)]) {
    try {
      rmSync(path, { force: true })
    } catch {
      /* nothing to clean */
    }
  }
}

/**
 * Before looking for the copy of a document being opened: if it has none under
 * its present path but one was made of this same file under an earlier path,
 * move that copy over. True when a copy was adopted.
 */
export function adoptMovedRecoveryCopy(dir: string, copyPath: string, filePath: string): boolean {
  if (existsSync(copyPath)) return false
  const file = fileIdentity(filePath)
  if (!file) return false
  let names: string[]
  try {
    names = readdirSync(dir)
  } catch {
    return false
  }
  for (const name of names) {
    if (!COPY_NAME.test(name)) continue
    const candidate = join(dir, name)
    if (readStamp(candidate)?.file !== file) continue
    try {
      renameSync(candidate, copyPath)
      rmSync(stampPathOf(candidate), { force: true })
      stampRecoveryCopy(copyPath, filePath)
      return true
    } catch (err) {
      console.warn('[recovery] adopting a moved copy failed:', err)
    }
  }
  return false
}

export interface UnclaimedRecovery {
  copyPath: string
  /** the document it was made of, when that is known */
  originalPath: string | null
  savedAtMs: number
}

/**
 * Copies no open will ever offer: the document is gone from the path they were
 * made for. `knownPaths` (recent files and the like) name copies made before
 * stamps existed.
 */
export function listUnclaimedRecoveries(
  dirs: readonly string[],
  knownPaths: readonly string[],
): UnclaimedRecovery[] {
  const byKey = new Map(knownPaths.map((path) => [recoveryKey(path), path]))
  const found: UnclaimedRecovery[] = []
  for (const dir of dirs) {
    let names: string[]
    try {
      names = readdirSync(dir)
    } catch {
      continue
    }
    for (const name of names) {
      const key = COPY_NAME.exec(name)?.[1]
      if (!key) continue
      const copyPath = join(dir, name)
      const originalPath = readStamp(copyPath)?.path ?? byKey.get(key) ?? null
      if (originalPath && existsSync(originalPath)) continue
      try {
        found.push({ copyPath, originalPath, savedAtMs: statSync(copyPath).mtimeMs })
      } catch {
        /* removed meanwhile */
      }
    }
  }
  return found.sort((a, b) => b.savedAtMs - a.savedAtMs)
}

/** `2026-12-22 14.05`, local time, valid in a file name everywhere */
function fileStamp(ms: number): string {
  const d = new Date(ms)
  const two = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}.${two(d.getMinutes())}`
}

/**
 * Copy unclaimed recoveries into `targetDir` under readable names. The copies in
 * the autosave folders stay; running it again adds nothing that is already there.
 */
export function exportRecoveries(
  recoveries: readonly UnclaimedRecovery[],
  targetDir: string,
  untitledName: string,
): string[] {
  const written: string[] = []
  if (recoveries.length > 0) mkdirSync(targetDir, { recursive: true })
  for (const { copyPath, originalPath, savedAtMs } of recoveries) {
    const ext = extname(copyPath)
    const base = originalPath ? basename(originalPath, extname(originalPath)) : untitledName
    try {
      const bytes = readFileSync(copyPath)
      for (let n = 1; ; n++) {
        const suffix = n === 1 ? '' : ` ${n}`
        const target = join(targetDir, `${base} (${fileStamp(savedAtMs)})${suffix}${ext}`)
        if (existsSync(target)) {
          if (!readFileSync(target).equals(bytes)) continue
        } else {
          copyFileSync(copyPath, target)
          const savedAt = new Date(savedAtMs)
          utimesSync(target, savedAt, savedAt)
        }
        written.push(target)
        break
      }
    } catch (err) {
      console.warn('[recovery] export failed:', copyPath, err)
    }
  }
  return written
}
