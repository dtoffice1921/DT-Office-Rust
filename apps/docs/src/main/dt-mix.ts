import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { shell } from 'electron'

/** DT Mix (exam shuffling): its bundle identifier and where to get it. */
export const DT_MIX_BUNDLE_ID = 'vn.mmix.dtmix'
export const DT_MIX_DOWNLOAD_URL = 'https://github.com/dtoffice1921/DTMix/releases/latest'

export type DtMixResult = 'ok' | 'missing' | 'no_file'

/**
 * Hand the saved document to DT Mix, which loads it as the exam to shuffle,
 * whether or not it is already running. Without DT Mix its download page opens.
 */
export async function openInDtMix(path: string | undefined): Promise<DtMixResult> {
  if (!path || !existsSync(path)) return 'no_file'
  if (process.platform === 'darwin') {
    const opened = await new Promise<boolean>((resolve) => {
      execFile('/usr/bin/open', ['-b', DT_MIX_BUNDLE_ID, path], (err) => resolve(!err))
    })
    if (opened) return 'ok'
  }
  void shell.openExternal(DT_MIX_DOWNLOAD_URL)
  return 'missing'
}
