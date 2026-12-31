/**
 * The Gemini key this process works with. It lives in GEMINI_API_KEY, where the
 * bundled CLI and older code look for it, with a copy for the time the variable
 * is unset. Node only.
 */
import { isMaskedSecretValue } from './secret-store'

let cachedKey = ''

export function cachedGeminiKey(): string {
  return cachedKey
}

export function rememberGeminiKey(key: string): void {
  cachedKey = key.trim()
}

/**
 * Takes over the Gemini settings a user just saved. An empty key means it was
 * removed: without forgetting it here the old one would stay in use, show up
 * again in Settings and be written back by the next save.
 */
export function applySavedGeminiSettings(
  gemini: { apiKey?: string; model?: string } | undefined,
): void {
  if (!gemini) return
  const key = gemini.apiKey?.trim()
  if (key === '') {
    delete process.env.GEMINI_API_KEY
    cachedKey = ''
  } else if (key !== undefined && !isMaskedSecretValue(key)) {
    process.env.GEMINI_API_KEY = key
  }
  const model = gemini.model?.trim()
  if (model) process.env.GEMINI_MODEL = model
}
