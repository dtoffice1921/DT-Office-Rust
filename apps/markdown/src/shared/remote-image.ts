/**
 * Pictures from the web, `![x](https://…)`, in the editor and in print.
 *
 * The page's policy lets it load no remote address, so these stayed blank on
 * screen while the exports had them. They are asked for as
 * `md-asset://remote/<address>`; the main process downloads them behind the
 * guard that refuses private hosts, which also covers plain `http:`.
 */
const PREFIX = 'md-asset://remote/'

export function remoteImageDisplayUrl(address: string): string {
  return PREFIX + encodeURIComponent(address)
}

/** The web address behind a display URL, or null when it is not one. */
export function remoteImageAddress(displayUrl: string): string | null {
  if (!displayUrl.startsWith(PREFIX)) return null
  try {
    const address = decodeURIComponent(displayUrl.slice(PREFIX.length))
    return /^https?:\/\//i.test(address) ? address : null
  } catch {
    return null
  }
}
