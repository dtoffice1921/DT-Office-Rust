import { describe, expect, it } from 'vitest'
import { mapMarkupAttributes } from '../src/markup-attributes'

const dropHandlers = (markup: string): string =>
  mapMarkupAttributes(markup, (_tag, name) => (name.startsWith('on') ? null : undefined))

describe('mapMarkupAttributes', () => {
  it('drops event handlers however they are written', () => {
    for (const handler of [
      'onclick="a()"',
      "onclick='a()'",
      'onclick=a()',
      'onclick = "a()"',
      'ONCLICK="a()"',
      'onclick',
    ]) {
      expect(dropHandlers(`<p id="x" ${handler}>t</p>`)).not.toMatch(/onclick/i)
      expect(dropHandlers(`<p/${handler}>t</p>`)).not.toMatch(/onclick/i)
      expect(dropHandlers(`<p title="a > b"${handler}>t</p>`)).not.toMatch(/onclick/i)
    }
  })

  it('keeps text and values that only look like handlers', () => {
    for (const markup of [
      '<text>Step one = 5</text>',
      '<div class="card online" title="Chapter one" data-x="a onclick=b">on = 1</div>',
      '<!-- <p onclick="a()"> -->',
      '<style>a::after { content: "<b onx=1>" }</style>',
      'a < b onclick="x"',
    ]) {
      expect(dropHandlers(markup)).toBe(markup)
    }
  })

  it('replaces a value and goes on after it', () => {
    const out = mapMarkupAttributes(
      `<a href=x>1</a><a HREF='y' id="k">2</a>`,
      (tag, name, value) => (tag === 'a' && name === 'href' ? `"${value}"` : undefined),
    )
    expect(out).toBe('<a href="&quot;x&quot;">1</a><a HREF="&quot;y&quot;" id="k">2</a>')
  })

  it('ends on broken markup and stays fast', () => {
    expect(dropHandlers('<p onclick="a()')).toBe('<p ')
    expect(dropHandlers('<p')).toBe('<p')
    const start = Date.now()
    dropHandlers(`${'<p title="'.repeat(50_000)}${'<'.repeat(50_000)}`)
    expect(Date.now() - start).toBeLessThan(2000)
  })
})
