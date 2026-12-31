import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  defaultUserConfigRoots,
  getGeminiApiKey,
  getResolvedAiSettingsFromFile,
  maskAiSettingsForIpc,
  registerSecretCipher,
  resetGeminiEnvCache,
  saveSanitizedAiSettingsToFile,
} from '../src/index'

let home: string
let file: string

// A home folder of its own: the settings of whoever runs the tests stay out of it.
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'gemini-key-'))
  vi.stubEnv('HOME', home)
  vi.stubEnv('USERPROFILE', home)
  vi.stubEnv('APPDATA', join(home, 'AppData', 'Roaming'))
  vi.stubEnv('XDG_CONFIG_HOME', join(home, '.config'))
  vi.stubEnv('DTOFFICE_USER_DATA', undefined)
  vi.stubEnv('GENOFFICE_USER_DATA', undefined)
  file = defaultUserConfigRoots(home).primaryAiSettingsPath
  mkdirSync(dirname(file), { recursive: true })
  delete process.env.GEMINI_API_KEY
  resetGeminiEnvCache()
})

afterEach(() => {
  rmSync(home, { recursive: true, force: true })
  vi.unstubAllEnvs()
  registerSecretCipher(null)
  delete process.env.GEMINI_API_KEY
  delete process.env.GEMINI_MODEL
  resetGeminiEnvCache()
})

/** What Settings does: read the masked copy, change the key, save. */
function saveFromSettings(change: (gemini: { apiKey: string }) => void): void {
  const shown = maskAiSettingsForIpc(getResolvedAiSettingsFromFile(file, null))
  change(shown.providers.gemini!)
  expect(saveSanitizedAiSettingsToFile(file, shown, null).ok).toBe(true)
}

const shownKey = (): string =>
  maskAiSettingsForIpc(getResolvedAiSettingsFromFile(file, null)).providers.gemini!.apiKey

describe('removing the Gemini key in Settings', () => {
  it('forgets it at once and does not write it back later', () => {
    saveFromSettings((gemini) => (gemini.apiKey = 'sample-key-0001'))
    expect(getGeminiApiKey()).toBe('sample-key-0001')
    expect(shownKey()).toContain('0001')

    saveFromSettings((gemini) => (gemini.apiKey = ''))
    expect(getGeminiApiKey()).toBe('')
    expect(shownKey()).toBe('')

    saveFromSettings(() => {})
    expect(readFileSync(file, 'utf8')).not.toContain('sample-key-0001')
  })

  it('keeps the key when another setting is saved', () => {
    saveFromSettings((gemini) => (gemini.apiKey = 'sample-key-0001'))
    saveFromSettings(() => {})
    expect(getGeminiApiKey()).toBe('sample-key-0001')
    expect(shownKey()).toContain('0001')
  })

  it('does not find it again in the profile of an older name', () => {
    const older = defaultUserConfigRoots(home).aiSettingsPaths[1]!
    mkdirSync(dirname(older), { recursive: true })
    writeFileSync(older, JSON.stringify({ providers: { gemini: { apiKey: 'sample-key-0002' } } }))
    expect(getGeminiApiKey()).toBe('sample-key-0002')

    saveFromSettings((gemini) => (gemini.apiKey = ''))
    resetGeminiEnvCache() // the next start
    expect(getGeminiApiKey()).toBe('')
  })

  it('respects a removal in the active profile when that is not the newest name', () => {
    const [, active, older] = defaultUserConfigRoots(home).aiSettingsPaths as [
      string,
      string,
      string,
    ]
    for (const [path, apiKey] of [
      [active, ''],
      [older, 'sample-key-0003'],
    ] as const) {
      mkdirSync(dirname(path), { recursive: true })
      writeFileSync(path, JSON.stringify({ providers: { gemini: { apiKey } } }))
    }
    expect(getGeminiApiKey()).toBe('')
  })
})

describe('looking for the Gemini key', () => {
  it('writes nothing: moving old keys is the job of the profile in use', () => {
    const older = defaultUserConfigRoots(home).aiSettingsPaths[1]!
    const before = JSON.stringify({ providers: { gemini: { apiKey: 'sample-key-0004' } } })
    mkdirSync(dirname(older), { recursive: true })
    writeFileSync(older, before)
    registerSecretCipher({
      isEncryptionAvailable: () => true,
      encryptString: (text) => Buffer.from(`sealed:${text}`),
      decryptString: (data) => data.toString().replace('sealed:', ''),
    })
    expect(getGeminiApiKey()).toBe('sample-key-0004')
    expect(readFileSync(older, 'utf8')).toBe(before)
    expect(existsSync(file)).toBe(false)
  })

  it('reads only the profile chosen for this run', () => {
    writeFileSync(file, JSON.stringify({ providers: { gemini: { apiKey: 'sample-key-0005' } } }))
    vi.stubEnv('DTOFFICE_USER_DATA', join(home, 'test-profile'))
    expect(getGeminiApiKey()).toBe('')
  })
})
