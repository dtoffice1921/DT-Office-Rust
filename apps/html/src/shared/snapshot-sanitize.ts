/**
 * Markup-level HTML sanitizer for frozen preview snapshots (runs in both main
 * and renderer as defense in depth alongside DOM sanitization and CSP
 * `script-src 'none'`).
 */

import { mapMarkupAttributes } from '@dtoffice/electron-utils/markup-attributes'

const URL_ATTRS = new Set(['href', 'xlink:href', 'src', 'poster', 'data', 'background'])

const CSS_IMPORT_RE =
  /@import\s+(?:url\s*\(\s*(?:"([^"]*)"|'([^']*)'|([^)"']*))\s*\)|"([^"]*)"|'([^']*)')[^;]*;?/gi

/**
 * Drops the CSS `@import` rules the print window would refuse to load anyway.
 * A sheet next to the document or on a public https host stays, like a
 * `<link rel="stylesheet">`: web fonts are often imported this way.
 */
export function stripCssImports(css: string): string {
  return css.replace(CSS_IMPORT_RE, (rule: string, ...groups: (string | undefined)[]) => {
    const url = normalizeControlFree(groups.slice(0, 5).find((g) => g !== undefined) ?? '')
    const scheme = /^([a-z][a-z0-9+.-]*):/.exec(url)?.[1]
    return scheme === undefined || scheme === 'https' || scheme === 'html-asset' ? rule : ''
  })
}

function normalizeControlFree(raw: string): string {
  return (
    raw
      // eslint-disable-next-line no-control-regex -- strip control/whitespace obfuscation before checking scheme
      .replace(/[\u0000-\u0020]+/g, '')
      .toLowerCase()
  )
}

function isDangerousScheme(rawUrl: string): boolean {
  const normalized = normalizeControlFree(rawUrl)
  return (
    normalized.startsWith('javascript:') ||
    normalized.startsWith('vbscript:') ||
    normalized.startsWith('data:text/html')
  )
}

function isSafeBaseHref(rawHref: string): boolean {
  return normalizeControlFree(rawHref).startsWith('html-asset://')
}

/**
 * Strip `<script>`, `<iframe>`, `<object>`, `<embed>`, untrusted `<base>`,
 * `<meta http-equiv="refresh">`, unsafe CSS `@import`, inline `on*` handlers, form submission `action`/`formaction`, external `<use>` links, and
 * `javascript:`/`vbscript:`/`data:text/html` URLs while keeping rendered DOM,
 * inline `<svg>`, `<style>`, and `<img src="data:image/...">`. `<foreignObject>`
 * stays, cleaned like the rest: Mermaid writes its labels into it.
 */
export function stripUnsafeSnapshotMarkup(html: string): string {
  const out = html
    .replace(/<script\b[^>]*>[\s\S]*?<\/script\s*>/gi, '')
    .replace(/<script\b[^>]*\/?>/gi, '')
    .replace(/<(iframe|object)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, '')
    .replace(/<(iframe|object|embed)\b[^>]*\/?>/gi, '')
    .replace(/<meta\b[^>]*http-equiv\s*=\s*(?:"refresh"|'refresh'|refresh)\b[^>]*>/gi, '')
    .replace(/<base\b([^<>]*)>/gi, (full, attrs: string) => {
      const m = /\shref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i.exec(attrs)
      const hrefVal = m ? (m[1] ?? m[2] ?? m[3] ?? '') : ''
      return isSafeBaseHref(hrefVal) ? full : ''
    })
    .replace(/<style(\b[^>]*)>([\s\S]*?)<\/style\s*>/gi, (_full, attrs: string, css: string) => {
      return `<style${attrs}>${stripCssImports(css)}</style>`
    })

  return mapMarkupAttributes(out, (tag, name, value) => {
    if (name.startsWith('on') || name === 'action' || name === 'formaction') return null
    if (tag === 'use' && (name === 'href' || name === 'xlink:href')) {
      return value.trim().startsWith('#') ? undefined : null
    }
    if (URL_ATTRS.has(name) && isDangerousScheme(value)) return name === 'href' ? '#' : null
    return undefined
  })
}
