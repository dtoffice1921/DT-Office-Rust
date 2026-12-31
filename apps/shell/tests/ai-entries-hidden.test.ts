// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, createElement, type ReactElement } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { AI_ENTRY_POINTS_VISIBLE } from '@dtoffice/i18n'
import { defaultAiSettings } from '@dtoffice/ai-provider'
import { Home } from '../src/renderer/src/Home'
import { SettingsModal } from '../src/renderer/src/SettingsModal'
import { LocaleProvider } from '../src/renderer/src/locale'

/** The shipped state: Home and Settings name AI nowhere until a pane asks for its settings. */

let root: Root
let container: HTMLDivElement

beforeEach(() => {
  HTMLElement.prototype.scrollTo = vi.fn()
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const none = async () => ({ entries: [], total: 0, totalAll: 0, offset: 0 })
  window.aiOffice = {
    folderRoots: async () => [],
    onFolderChanged: () => () => {},
    recents: none,
    starred: none,
    starredGroups: async () => [],
    accountStatus: async () => ({ loggedIn: false }),
    onOpenSettings: () => () => {},
    onAccountLogin: () => () => {},
    kbList: async () => [],
    aiGetSettings: async () => defaultAiSettings(),
    aiGskStatus: async () => ({ loggedIn: false }),
    onAiSettingsChanged: () => () => {},
    getTheme: async () => 'system',
    getDefaultSaveDir: async () => '',
    getAnalyticsEnabled: async () => true,
    getAiPanelPrefs: async () => ({}),
    getUpdateChannel: async () => 'stable',
    getAppVersion: async () => '1.0.0',
    githubStars: async () => null,
  } as unknown as Window['aiOffice']
  container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
})
afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

const show = (children: ReactElement) =>
  act(async () => root.render(createElement(LocaleProvider, { initial: 'en', children })))

const settings = (section?: string) =>
  createElement(SettingsModal, {
    onClose: vi.fn(),
    target: section ? { section } : null,
  } as never)

const sections = () =>
  [...container.querySelectorAll('.set-nav-item')].map((el) => el.textContent?.trim())

describe('with the AI entries hidden', () => {
  it('is the default', () => expect(AI_ENTRY_POINTS_VISIBLE).toBe(false))

  it('leaves AI out of the Home screen', async () => {
    await show(createElement(Home))
    expect(container.querySelectorAll('.quick-card').length).toBeGreaterThan(5)
    expect(container.textContent).not.toMatch(/\bAI\b/)
  })

  it('lists no AI section in Settings, and says nothing of AI under General', async () => {
    await show(settings())
    expect(sections()).toEqual(['General', 'About'])
    expect(container.textContent).not.toMatch(/\bAI\b/)
  })

  it('opens the model settings when the pane asks for them', async () => {
    await show(settings('aiModel'))
    expect(sections().length).toBeGreaterThan(2)
    expect(sections().join('\n')).toMatch(/\bAI\b/)
  })
})
