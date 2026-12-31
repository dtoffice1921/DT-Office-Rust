/** @vitest-environment jsdom */
import { act, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  aiPanelInitiallyOpen,
  applyAiPanelPrefs,
  useAiSidebarEnabled,
} from '../src/ai-panel-prefs-store'

/** With the AI entries hidden the rail is the only way into the pane. */
describe('the assistant pane with the AI entries hidden', () => {
  afterEach(() => {
    applyAiPanelPrefs({})
    vi.unstubAllGlobals()
  })

  it('starts collapsed whatever was saved', () => {
    applyAiPanelPrefs({ showAiSidebar: true, openInNewDocs: true })
    expect(aiPanelInitiallyOpen('k')).toBe(false)
  })

  it('keeps the rail even when the switch was saved as off', () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    applyAiPanelPrefs({ showAiSidebar: false })
    const seen: boolean[] = []
    const closed = vi.fn()
    const Dock = () => {
      seen.push(useAiSidebarEnabled(closed))
      return null
    }
    const root = createRoot(document.createElement('div'))
    act(() => root.render(createElement(Dock)))
    expect(seen.at(-1)).toBe(true)
    expect(closed).not.toHaveBeenCalled()
    act(() => root.unmount())
  })
})
