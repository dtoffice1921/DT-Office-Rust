import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig, externalizeDepsPlugin } from 'electron-vite'
import type { Plugin } from 'vite'
import { compact } from '../../tools/compact-build'

/**
 * Univer buffers its events with RxJS `bufferTime`, which ticks for as long as a
 * workbook is open. Point those imports at an operator that ticks only when
 * there is something to deliver (src/renderer/buffer-on-demand.ts).
 */
function univerBufferOnDemand(): Plugin {
  const operator = fileURLToPath(new URL('./src/renderer/buffer-on-demand.ts', import.meta.url))
  const rxjsImport = /import \{([^}]*)\bbufferTime\b,?([^}]*)\} from ("rxjs(?:\/operators)?");/
  let replaced = 0
  return {
    name: 'univer-buffer-on-demand',
    apply: 'build',
    enforce: 'pre',
    transform(code, id) {
      if (!id.includes('/@univerjs/') || !code.includes('bufferTime')) return null
      const next = code.replace(
        rxjsImport,
        (_match, before: string, after: string, from: string) =>
          `import {${before}${after}} from ${from}; ` +
          `import { bufferOnDemand as bufferTime } from ${JSON.stringify(operator)};`,
      )
      if (next === code) return null
      replaced += 1
      return { code: next, map: null }
    },
    buildEnd(error) {
      // an upgrade that renames the import must not bring the timers back unnoticed
      if (!error && replaced === 0) this.error('no Univer bufferTime import found to replace')
    },
  }
}

export default defineConfig({
  main: compact(
    {
      // @dtoffice/* workspace packages ship TS source (no build step, no
      // compiled entry point) — externalizing them makes Node's ESM loader try
      // to resolve their relative imports at runtime and fail. Bundle those;
      // externalize everything else (Electron, zod, node builtins).
      plugins: [
        externalizeDepsPlugin({
          exclude: [
            '@dtoffice/ai-provider',
            '@dtoffice/agent-core',
            '@dtoffice/ai-search',
            '@dtoffice/docx-engine',
            '@dtoffice/file-parse',
            '@dtoffice/electron-utils',
            '@dtoffice/i18n',
            '@dtoffice/ui',
            '@dtoffice/pptx-render',
            '@dtoffice/xlsx-gateway',
          ],
        }),
      ],
    },
    { keepNames: true },
  ),
  preload: compact(
    {
      // Sandboxed preload scripts cannot require arbitrary npm packages at
      // runtime, so the drop-open bridge must be bundled, not externalized.
      plugins: [
        externalizeDepsPlugin({ exclude: ['@dtoffice/electron-utils', '@dtoffice/xlsx-gateway'] }),
      ],
    },
    { sandboxed: true },
  ),
  renderer: compact({
    plugins: [
      react(),
      univerBufferOnDemand(),
      {
        name: 'strip-dev-ws-csp',
        apply: 'build',
        transformIndexHtml(html: string) {
          return html.replace(/\s+ws:\/\/localhost:\*/g, '').replace(/ws:\/\/localhost:\*\s*/g, '')
        },
      },
    ],
  }),
})
