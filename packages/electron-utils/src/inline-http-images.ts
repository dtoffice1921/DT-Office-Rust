import { mapMarkupAttributes } from './markup-attributes'
import { MAX_REMOTE_IMAGE_BYTES, fetchRemoteImage, readBodyCapped } from './remote-image'

/**
 * Hidden print windows refuse every plain `http:` request: a host name can
 * point at a machine on the local network, and nothing proves who answered. The
 * pictures of a page are therefore downloaded here first, behind the guard that
 * checks the address it connects to, and written into the page as data.
 *
 * A picture that does not arrive in time keeps its address and prints blank.
 */
const HTTP_URL = /^\s*http:\/\//i
const CSS_HTTP_URL = /url\(\s*(['"]?)(http:\/\/[^'")\s]+)\1\s*\)/gi
const STYLE_SECTION = /(<style\b[^>]*>)([\s\S]*?)(<\/style)/gi
const DEFAULT_TIMEOUT_MS = 15_000

export interface InlineHttpImagesOptions {
  /** picture bytes as a data URL, or null when there is none to show */
  load?: (address: string) => Promise<string | null>
  timeoutMs?: number
}

async function loadAsDataUrl(address: string): Promise<string | null> {
  const response = await fetchRemoteImage(address, { retryDelaysMs: [] })
  const type = response?.headers.get('content-type')?.split(';')[0]?.trim().toLowerCase()
  if (!response?.ok || !type?.startsWith('image/')) return null
  const bytes = await readBodyCapped(response, MAX_REMOTE_IMAGE_BYTES)
  return `data:${type};base64,${Buffer.from(bytes).toString('base64')}`
}

const decodeAmp = (value: string): string => value.replace(/&amp;/gi, '&')

/** Every place a page shows a picture; `swap` gives the new address or null to keep it. */
function mapImageAddresses(markup: string, swap: (address: string) => string | null): string {
  const inCss = (css: string): string =>
    css.replace(CSS_HTTP_URL, (whole, _quote: string, address: string) => {
      const next = swap(decodeAmp(address))
      return next ? `url(${next})` : whole
    })
  const attributes = mapMarkupAttributes(markup, (tag, name, value) => {
    if (name === 'style') {
      const next = inCss(value)
      return next === value ? undefined : next
    }
    const isPicture =
      (name === 'src' && (tag === 'img' || tag === 'input')) ||
      (tag === 'image' && (name === 'href' || name === 'xlink:href')) ||
      (tag === 'video' && name === 'poster')
    if (isPicture && HTTP_URL.test(value)) return swap(decodeAmp(value.trim())) ?? undefined
    // a browser prefers these over src, and they would be refused
    if (name === 'srcset' && /(^|,)\s*http:\/\//i.test(value)) return null
    return undefined
  })
  return attributes.replace(
    STYLE_SECTION,
    (_whole, open: string, css: string, close: string) => open + inCss(css) + close,
  )
}

export async function inlineHttpImages(
  markup: string,
  { load = loadAsDataUrl, timeoutMs = DEFAULT_TIMEOUT_MS }: InlineHttpImagesOptions = {},
): Promise<string> {
  const loaded = new Map<string, string | null>()
  mapImageAddresses(markup, (address) => {
    loaded.set(address, null)
    return null
  })
  if (loaded.size === 0) return markup
  let timer: ReturnType<typeof setTimeout> | undefined
  const deadline = new Promise<void>((done) => {
    timer = setTimeout(done, timeoutMs)
  })
  const all = [...loaded.keys()].map(async (address) => {
    const data = await load(address).catch(() => null)
    loaded.set(address, data)
  })
  await Promise.race([Promise.all(all), deadline])
  clearTimeout(timer)
  return mapImageAddresses(markup, (address) => loaded.get(address) ?? null)
}
