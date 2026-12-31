import { test, expect } from '@playwright/test'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { launchShell, closeAndSaveVideo } from './helpers'

/**
 * The first page load can hang with no response (macOS, while the Keychain prompt
 * after an update is open); the window then stayed white. Here the first request
 * is never answered, as in that hang: the shell has to load the page again.
 */
test('a first load that never gets a response is started over', async () => {
  test.setTimeout(90_000)
  const launched = await launchShell({ onboardingSeen: true, videoDir: 'shell-stalled-load' })
  try {
    const file = join(launched.userDataDir, 'stalled.html')
    writeFileSync(file, '<!doctype html><title>loaded</title>')
    const url = pathToFileURL(file).toString()
    const result = await launched.app.evaluate(async ({ BrowserWindow, session }, target) => {
      const ses = session.fromPartition('stalled-load-test')
      let requests = 0
      ses.webRequest.onBeforeRequest((_details, callback) => {
        if (++requests > 1) callback({})
      })
      const win = new BrowserWindow({ show: false, webPreferences: { session: ses } })
      await win.loadURL(target)
      const title = await win.webContents.executeJavaScript('document.title')
      win.destroy()
      return { requests, title }
    }, url)
    expect(result).toEqual({ requests: 2, title: 'loaded' })
  } finally {
    await closeAndSaveVideo(launched, 'shell-stalled-load')
  }
})
