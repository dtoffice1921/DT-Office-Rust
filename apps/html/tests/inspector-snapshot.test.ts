// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import inspectorSource from '../src/renderer/preview/inspector.js?raw'
import { sanitizeSnapshotHtml } from '../src/renderer/preview/snapshot'

/** Runs the real inspector against this document and asks it for a snapshot. */
async function snapshot(): Promise<Document> {
  const html = await new Promise<string>((resolve) => {
    const parent = {
      postMessage(_data: unknown, _origin: string, transfer: MessagePort[]) {
        const port = transfer[0]!
        port.onmessage = (event: MessageEvent) => {
          if (event.data?.type !== 'gx:snapshot') return
          port.close()
          resolve(event.data.html as string)
        }
        port.postMessage({ type: 'gx:channel-ack', version: 1 })
        port.postMessage({ type: 'gx:captureSnapshot', requestId: 'r', waitMs: 50 })
      },
    }
    const view = new Proxy(window, {
      get(target, prop) {
        if (prop === 'parent') return parent
        const value = Reflect.get(target, prop)
        return typeof value === 'function' ? value.bind(target) : value
      },
    })
    new Function('window', inspectorSource)(view)
  })
  return new DOMParser().parseFromString(sanitizeSnapshotHtml(html), 'text/html')
}

afterEach(() => {
  document.head.innerHTML = ''
  document.body.innerHTML = ''
})

describe('inspector snapshot for print and PDF', () => {
  it('keeps what was typed into a form, but no password', async () => {
    document.body.innerHTML = `
      <input id="name" value="old"><input id="secret" type="password">
      <input id="yes" type="checkbox"><input id="no" type="checkbox" checked>
      <textarea id="note">old</textarea>
      <select id="pick"><option selected>a</option><option>b</option></select>`
    const field = (id: string) => document.getElementById(id) as HTMLInputElement
    field('name').value = 'Lan "A" <b>'
    field('secret').value = 'hunter2'
    field('yes').checked = true
    field('no').checked = false
    field('note').value = 'first\nsecond'
    field('pick').value = 'b'

    const copy = await snapshot()
    const copied = (id: string) => copy.getElementById(id) as HTMLInputElement
    expect(copied('name').value).toBe('Lan "A" <b>')
    expect(copied('yes').checked).toBe(true)
    expect(copied('no').checked).toBe(false)
    expect(copied('note').value).toBe('first\nsecond')
    expect(copied('pick').value).toBe('b')
    expect(copy.documentElement.outerHTML).not.toContain('hunter2')
  })

  it('keeps style rules that a script inserted', async () => {
    const inserted = document.createElement('style')
    const written = document.createElement('style')
    written.textContent = '.b { color: blue }'
    document.head.append(inserted, written)
    inserted.sheet!.insertRule('.a { color: red; }')

    const styles = [...(await snapshot()).querySelectorAll('style')].map((s) => s.textContent)
    expect(styles.some((css) => /\.a\s*{\s*color: red;?\s*}/.test(css ?? ''))).toBe(true)
    expect(styles).toContain('.b { color: blue }')
  })

  it('keeps diagram labels in foreignObject without their handlers', async () => {
    document.body.innerHTML =
      '<svg><foreignObject><div onclick="x()">Start</div></foreignObject></svg>'
    const label = (await snapshot()).querySelector('foreignObject div')
    expect(label?.textContent).toBe('Start')
    expect(label?.hasAttribute('onclick')).toBe(false)
  })

  it('has what web components draw, nested ones too, without their scripts', async () => {
    document.body.innerHTML = '<x-card id="card"><b>slotted</b></x-card>'
    const outer = document.getElementById('card')!.attachShadow({ mode: 'open' })
    outer.innerHTML =
      '<style>p{color:red}</style><p onclick="go()">outer <slot></slot></p><input><script>run()</script><x-inner></x-inner>'
    outer.querySelector('input')!.value = 'typed'
    outer.querySelector('x-inner')!.attachShadow({ mode: 'open' }).innerHTML =
      '<a href="javascript:run()">inner</a>'

    const copy = await snapshot()
    const card = copy.getElementById('card')!
    expect(card.querySelector('b')?.textContent).toBe('slotted')
    const template = card.firstElementChild as HTMLTemplateElement
    expect(template.getAttribute('shadowrootmode')).toBe('open')
    expect(template.content.querySelector('p')?.outerHTML).toBe('<p>outer <slot></slot></p>')
    expect(template.content.querySelector('input')?.getAttribute('value')).toBe('typed')
    expect(template.content.querySelector('script')).toBeNull()
    const inner = template.content.querySelector('x-inner')!.firstElementChild
    expect((inner as HTMLTemplateElement).content.querySelector('a')?.outerHTML).toBe(
      '<a href="#">inner</a>',
    )
  })
})
