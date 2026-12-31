import { describe, expect, it } from 'vitest'
import { inlineHttpImages } from '../src/inline-http-images'

const load = async (address: string) => `data:image/png;base64,${address.length}`

describe('inlineHttpImages', () => {
  it('writes plain http pictures into the page, wherever it shows them', async () => {
    const page =
      '<style>body{background:url("http://a.vn/bg.png")}</style>' +
      '<img alt="x" src="http://a.vn/i.png?a=1&amp;b=2" srcset="http://a.vn/i2.png 2x">' +
      '<div style="background: url(\'http://a.vn/d.png\')">see url(http://a.vn/text.png)</div>' +
      '<svg><image href="http://a.vn/s.png"/></svg>'
    const asked: string[] = []
    const out = await inlineHttpImages(page, {
      load: async (address) => {
        asked.push(address)
        return load(address)
      },
    })
    expect(asked.sort()).toEqual([
      'http://a.vn/bg.png',
      'http://a.vn/d.png',
      'http://a.vn/i.png?a=1&b=2',
      'http://a.vn/s.png',
    ])
    expect(out).not.toContain('src="http:')
    expect(out).not.toContain('srcset')
    expect(out).toContain('body{background:url(data:image/png;base64,')
    // the words of the page are not addresses
    expect(out).toContain('see url(http://a.vn/text.png)')
  })

  it('leaves everything else alone', async () => {
    const page =
      '<img src="https://a.vn/i.png" srcset="https://a.vn/2.png 2x"><img src="local.png"><a href="http://a.vn">x</a>'
    expect(await inlineHttpImages(page, { load })).toBe(page)
  })

  it('a picture that fails or never answers keeps its address', async () => {
    const page =
      '<img src="http://a.vn/slow.png"><img src="http://a.vn/bad.png"><img src="http://a.vn/ok.png">'
    const out = await inlineHttpImages(page, {
      timeoutMs: 30,
      load: (address) =>
        address.endsWith('slow.png')
          ? new Promise<never>(() => {})
          : address.endsWith('bad.png')
            ? Promise.reject(new Error('refused'))
            : load(address),
    })
    expect(out).toContain('src="http://a.vn/slow.png"')
    expect(out).toContain('src="http://a.vn/bad.png"')
    expect(out).not.toContain('ok.png')
  })
})
