import { Editor } from '@tiptap/core'
import { afterEach, describe, expect, it } from 'vitest'
import { remoteImageAddress, remoteImageDisplayUrl } from '../src/shared/remote-image'
import { unresolveImageSrc } from '../src/renderer/editor/localImage'
import { buildExtensions } from '../src/renderer/editor/extensions'

const ADDRESS = 'https://x.test/a b/%E5%9B%BE.png?w=1&h=2#f'

describe('pictures from the web', () => {
  let editor: Editor | null = null
  afterEach(() => editor?.destroy())

  it('go through the guarded loader and come back unchanged', () => {
    const shown = remoteImageDisplayUrl(ADDRESS)
    expect(remoteImageAddress(shown)).toBe(ADDRESS)
    expect(unresolveImageSrc(shown, '/docs')).toBe(ADDRESS)
    // a file, or an address that is not the web, never reaches the network
    expect(remoteImageAddress('md-asset:///remote/a.png')).toBeNull()
    expect(remoteImageAddress(remoteImageDisplayUrl('file:///etc/passwd'))).toBeNull()
    expect(remoteImageAddress('md-asset://remote/%')).toBeNull()
  })

  it('keep their own address when copied to another app', () => {
    editor = new Editor({
      extensions: buildExtensions({
        slashController: {
          onOpen: () => {},
          onUpdate: () => {},
          onKeyDown: () => false,
          onClose: () => {},
        },
        slashItems: () => [],
      }),
      content: '',
    })
    editor.commands.setContent({
      type: 'doc',
      content: [
        {
          type: 'paragraph',
          content: [
            { type: 'text', text: 'see ' },
            { type: 'image', attrs: { src: 'https://x.test/a.png', alt: 'pic' } },
          ],
        },
      ],
    })
    expect(editor.view.dom.querySelector('img[alt=pic]')?.getAttribute('src')).toBe(
      'md-asset://remote/https%3A%2F%2Fx.test%2Fa.png',
    )
    const copied = editor.view.serializeForClipboard(editor.state.doc.slice(0))
    expect(copied.dom.querySelector('img')?.getAttribute('src')).toBe('https://x.test/a.png')
  })
})
