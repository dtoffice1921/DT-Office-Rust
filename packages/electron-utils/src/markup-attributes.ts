/**
 * Rewrites attributes in serialized HTML or SVG without a DOM, for code that
 * sanitizes markup in a main process.
 *
 * It walks tags the way an HTML parser does, so only real attributes are
 * visited. A pattern over the whole text cannot tell `onclick="…"` from the
 * words " one = 5" on a slide, or from the class in `class="card online"`.
 */

const TAG_OPEN = /<([a-z][^\s/>]*)/iy
const SPACE_OR_SLASH = /[\s/]/
const NAME_END = /[\s/>=]/

/**
 * Called for every attribute with its lower-case tag and name and its value as
 * written (entities are not decoded). Return `null` to drop the attribute, a
 * string to replace the value, or `undefined` to keep it.
 */
export type AttributeVisitor = (
  tag: string,
  name: string,
  value: string,
) => string | null | undefined

export function mapMarkupAttributes(markup: string, visit: AttributeVisitor): string {
  const { length } = markup
  let out = ''
  let copied = 0
  let i = markup.indexOf('<')
  while (i !== -1 && i < length) {
    if (markup.startsWith('<!--', i)) {
      const end = markup.indexOf('-->', i + 4)
      if (end === -1) break
      i = markup.indexOf('<', end + 3)
      continue
    }
    TAG_OPEN.lastIndex = i
    const open = TAG_OPEN.exec(markup)
    if (!open?.[1]) {
      i = markup.indexOf('<', i + 1)
      continue
    }
    const tag = open[1].toLowerCase()
    i = TAG_OPEN.lastIndex
    while (i < length) {
      while (i < length && SPACE_OR_SLASH.test(markup.charAt(i))) i += 1
      if (i >= length) break
      if (markup.charAt(i) === '>') {
        i += 1
        break
      }
      const nameStart = i
      i += 1
      while (i < length && !NAME_END.test(markup.charAt(i))) i += 1
      const nameEnd = i
      let value = ''
      let next = i
      while (next < length && /\s/.test(markup.charAt(next))) next += 1
      if (markup.charAt(next) === '=') {
        next += 1
        while (next < length && /\s/.test(markup.charAt(next))) next += 1
        const quote = markup.charAt(next)
        if (quote === '"' || quote === "'") {
          const close = markup.indexOf(quote, next + 1)
          value = markup.slice(next + 1, close === -1 ? length : close)
          i = close === -1 ? length : close + 1
        } else {
          i = next
          while (i < length && !/[\s>]/.test(markup.charAt(i))) i += 1
          value = markup.slice(next, i)
        }
      }
      const verdict = visit(tag, markup.slice(nameStart, nameEnd).toLowerCase(), value)
      if (verdict === undefined) continue
      out += markup.slice(copied, nameStart)
      if (verdict !== null) {
        out += `${markup.slice(nameStart, nameEnd)}="${verdict.replace(/"/g, '&quot;')}"`
      }
      copied = i
    }
    // Text in these elements is not markup: `<` there opens no tag.
    if (tag === 'style' || tag === 'script') {
      const close = markup.slice(i).search(new RegExp(`</${tag}`, 'i'))
      if (close === -1) break
      i += close
    }
    i = markup.indexOf('<', i)
  }
  return out + markup.slice(copied)
}
