import { test, expect } from '@playwright/test'
import { mkdtemp, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { launchShell, closeAndSaveVideo, waitForPageWithUrl } from './helpers'

const PIXEL =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='

/** The page's own policy refuses remote pictures, so they come through the main process. */
test('pictures from the web show in the Markdown editor', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'genoffice-md-web-'))
  const file = join(dir, 'web.md')
  await writeFile(
    file,
    '# Web\n\n![web](http://1.1.1.1/a.png)\n\n![inner](http://10.0.0.1/b.png)\n',
  )

  // A proxy that answers everything itself: a public address, and no network.
  const asked: string[] = []
  const proxy = createServer((request, response) => {
    asked.push(request.url ?? '')
    response.setHeader('content-type', 'image/png')
    response.end(Buffer.from(PIXEL, 'base64'))
  })
  proxy.on('connect', (request, socket) => {
    asked.push(request.url ?? '')
    // the tunnel leads back here, so the request inside it is answered too
    socket.write('HTTP/1.1 200 OK\r\n\r\n')
    proxy.emit('connection', socket)
  })
  await new Promise<void>((done) => proxy.listen(0, '127.0.0.1', done))
  const proxyUrl = `http://127.0.0.1:${(proxy.address() as AddressInfo).port}`

  const launched = await launchShell({
    onboardingSeen: true,
    videoDir: 'md-web-image',
    openFile: file,
    env: {
      HTTP_PROXY: proxyUrl,
      HTTPS_PROXY: proxyUrl,
      http_proxy: proxyUrl,
      https_proxy: proxyUrl,
    },
  })
  try {
    const page = await waitForPageWithUrl(launched.app, '://markdown/')
    const width = (alt: string) =>
      page.evaluate(
        (name) => document.querySelector<HTMLImageElement>(`img[alt="${name}"]`)?.naturalWidth,
        alt,
      )
    await expect.poll(() => width('web')).toBe(1)
    // an address on this machine or its network is refused before any request
    expect(await width('inner')).toBe(0)
    expect(asked.filter((url) => url.includes('10.0.0.1'))).toEqual([])
  } finally {
    await closeAndSaveVideo(launched, 'md-web-image')
    proxy.close()
  }
})
