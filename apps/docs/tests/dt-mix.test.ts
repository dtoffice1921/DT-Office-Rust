// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  execFile: vi.fn(),
  openExternal: vi.fn(async () => undefined),
}))
vi.mock('node:child_process', () => ({ execFile: mocks.execFile }))
vi.mock('electron', () => ({ shell: { openExternal: mocks.openExternal } }))

import { DT_MIX_BUNDLE_ID, DT_MIX_DOWNLOAD_URL, openInDtMix } from '../src/main/dt-mix'

const platform = process.platform
const on = (value: NodeJS.Platform) => Object.defineProperty(process, 'platform', { value })
const openExits = (error: Error | null) =>
  mocks.execFile.mockImplementation((_file, _args, done: (e: Error | null) => void) => done(error))

beforeEach(() => vi.clearAllMocks())
afterEach(() => on(platform))

describe('openInDtMix', () => {
  it('hands the file to DT Mix by its bundle identifier', async () => {
    on('darwin')
    openExits(null)
    expect(await openInDtMix(__filename)).toBe('ok')
    expect(mocks.execFile.mock.calls[0]!.slice(0, 2)).toEqual([
      '/usr/bin/open',
      ['-b', DT_MIX_BUNDLE_ID, __filename],
    ])
    expect(mocks.openExternal).not.toHaveBeenCalled()
  })

  it('opens the download page when DT Mix is not installed', async () => {
    on('darwin')
    openExits(new Error('Unable to find application'))
    expect(await openInDtMix(__filename)).toBe('missing')
    expect(mocks.openExternal).toHaveBeenCalledWith(DT_MIX_DOWNLOAD_URL)
  })

  it('does nothing without a file on disk', async () => {
    expect(await openInDtMix(undefined)).toBe('no_file')
    expect(await openInDtMix('/nowhere/exam.docx')).toBe('no_file')
    expect(mocks.execFile).not.toHaveBeenCalled()
  })
})
