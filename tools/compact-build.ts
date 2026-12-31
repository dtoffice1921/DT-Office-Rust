/**
 * Output settings shared by every app's electron.vite.config.ts.
 *
 * electron-vite turns minification off, so the shipped bundles were about twice
 * the size they need to be, on disk and as source text in memory. Packing then
 * rewrites the big ones to one byte per character (tools/one-byte-js.cjs).
 *
 * Dev builds stay readable.
 */
import type { Plugin, UserConfig } from 'vite'

interface CompactOptions {
  /**
   * Leave every identifier as written. Main processes need it: pdf.js decides
   * whether to show an annotation by its class name, and html2docx sends the
   * source of functions to a page, so neither may be renamed or wrapped.
   */
  keepNames?: boolean
  /**
   * The section is a preload. Preloads run sandboxed, where `require` finds
   * electron and nothing else: any other import left outside the bundle stops
   * the whole script, and the app then waits forever for its bridge. Unit tests
   * cannot see it, so the build fails instead.
   */
  sandboxed?: boolean
}

function onlyElectronImports(): Plugin {
  return {
    name: 'sandboxed-preload-imports',
    generateBundle(_options, bundle) {
      for (const chunk of Object.values(bundle)) {
        if (chunk.type !== 'chunk') continue
        const outside = [...chunk.imports, ...chunk.dynamicImports].filter(
          (id) => id !== 'electron',
        )
        if (outside.length > 0) {
          this.error(
            `${chunk.fileName} is sandboxed and cannot load ${outside.join(', ')}: bundle it`,
          )
        }
      }
    },
  }
}

export function compact<T extends UserConfig>(input: T, options: CompactOptions = {}): T {
  const section = options.sandboxed
    ? { ...input, plugins: [...(input.plugins ?? []), onlyElectronImports()] }
    : input
  if (process.env.NODE_ENV_ELECTRON_VITE === 'development') return section
  return {
    ...section,
    build: { ...section.build, minify: 'esbuild' },
    esbuild: {
      legalComments: 'none',
      ...(options.keepNames
        ? { minifyIdentifiers: false, minifySyntax: true, minifyWhitespace: true }
        : {}),
    },
  }
}
