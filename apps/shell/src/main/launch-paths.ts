import { existsSync } from 'node:fs'
import { decodeOpenFilePath } from '@dtoffice/electron-utils/external-cache'

export {
  decodeOpenFilePath,
  exportAttachmentFromAppleNotes,
  externalCacheTarget,
  findCachedCopy,
  isAppleNotesAttachmentPath,
  isReadableFile,
  isTemporaryOrCachePath,
  preserveTempOrCacheFile,
  resolveMissingDocFile,
} from '@dtoffice/electron-utils/external-cache'

/** Every extension the suite opens; also the contract the packaged file
 *  associations must advertise (tests/file-associations.test.ts), so a file
 *  the app accepts is one the OS can send it. */
export const LAUNCHABLE_EXTS = [
  'docx',
  'doc',
  'dot',
  'odt',
  'ott',
  'hwpx',
  'hwp',
  'xlsx',
  'xlsm',
  'xls',
  'csv',
  'tsv',
  'ods',
  'ots',
  'pptx',
  'odp',
  'otp',
  'pdf',
  'md',
  'markdown',
  'txt',
  'json',
  'html',
  'htm',
] as const

const SUPPORTED_LAUNCH_RE = new RegExp(`\\.(${LAUNCHABLE_EXTS.join('|')})$`, 'i')
const UNSUPPORTED_LAUNCH_RE = /\.(rtf|ppt|pps|xlsb|pages|key|numbers)$/i

interface LaunchPayload {
  launchPaths?: unknown
  launchPath?: unknown
}

function payloadLaunchPaths(additionalData: unknown): string[] {
  if (!additionalData || typeof additionalData !== 'object') return []
  const data = additionalData as LaunchPayload
  const paths = Array.isArray(data.launchPaths)
    ? data.launchPaths.filter((path): path is string => typeof path === 'string' && path.length > 0)
    : []
  if (typeof data.launchPath === 'string' && data.launchPath.length > 0) paths.push(data.launchPath)
  return paths
}

export function collectLaunchPaths(
  argv: readonly string[],
  additionalData?: unknown,
  exists: (path: string) => boolean = existsSync,
): string[] {
  const normalizedArgv = argv.map(decodeOpenFilePath)
  const supported = normalizedArgv.filter((path) => SUPPORTED_LAUNCH_RE.test(path) && exists(path))
  const payload = payloadLaunchPaths(additionalData).map(decodeOpenFilePath)
  const fallback =
    supported.length === 0 && payload.length === 0
      ? normalizedArgv.find((path) => UNSUPPORTED_LAUNCH_RE.test(path) && exists(path))
      : undefined
  return [...new Set([...supported, ...payload, ...(fallback ? [fallback] : [])])]
}
