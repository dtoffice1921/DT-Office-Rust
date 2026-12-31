import { existsSync, readFileSync } from 'node:fs'
import {
  decryptAiSettingsSecretsWithReport,
  decryptKeyRecordWithReport,
  hardenSettingsFilePermissions,
  removeUnreadableAiSecret,
  type SafeStorageLike,
  type SecretCipher,
} from '@dtoffice/ai-provider'
import { readAppSettings, writeAppSetting } from './app-settings'

export interface UnreadableSecretsReport {
  aiSlots: string[]
  fileSearchKeys: string[]
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value)
}

/** Report AI slots and fileSearch keys/jevKeys whose encrypted secrets cannot be decrypted. */
export function collectUnreadableSecrets(
  aiSettingsPath: string,
  appSettingsPath: string,
  storage?: SafeStorageLike | SecretCipher | null,
): UnreadableSecretsReport {
  let aiSlots: string[] = []
  if (existsSync(aiSettingsPath)) {
    try {
      aiSlots = decryptAiSettingsSecretsWithReport(
        JSON.parse(readFileSync(aiSettingsPath, 'utf8')),
        storage,
      ).failedSlots
    } catch {
      aiSlots = []
    }
  }
  const rawFs = readAppSettings(appSettingsPath).fileSearch
  if (!isRecord(rawFs)) return { aiSlots, fileSearchKeys: [] }

  const failed = new Set<string>()
  for (const record of [rawFs.keys, rawFs.jevKeys]) {
    if (!isRecord(record)) continue
    for (const key of decryptKeyRecordWithReport(record, storage).failedKeys) {
      failed.add(key)
    }
  }
  return { aiSlots, fileSearchKeys: [...failed] }
}

/** Remove one key that `collectUnreadableSecrets` reports; the user asked for it. */
export function removeUnreadableSecret(
  aiSettingsPath: string,
  appSettingsPath: string,
  secret: { aiSlot?: unknown; fileSearchKey?: unknown },
  storage?: SafeStorageLike | SecretCipher | null,
): boolean {
  if (typeof secret.aiSlot === 'string')
    return existsSync(aiSettingsPath)
      ? removeUnreadableAiSecret(aiSettingsPath, secret.aiSlot, storage)
      : false
  const key = secret.fileSearchKey
  const rawFs = readAppSettings(appSettingsPath).fileSearch
  if (typeof key !== 'string' || !isRecord(rawFs)) return false
  let removed = false
  const next = { ...rawFs }
  for (const field of ['keys', 'jevKeys']) {
    const record = rawFs[field]
    if (!isRecord(record)) continue
    if (!decryptKeyRecordWithReport(record, storage).failedKeys.includes(key)) continue
    const { [key]: _gone, ...rest } = record
    next[field] = rest
    removed = true
  }
  if (removed) {
    writeAppSetting(appSettingsPath, 'fileSearch', next)
    hardenSettingsFilePermissions(appSettingsPath)
  }
  return removed
}
