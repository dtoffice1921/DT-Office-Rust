# CLAUDE.md

Guidance for AI agents and human contributors working in this repo.

## Theming rules (mandatory)

The suite supports light / dark / system UI themes. The switching mechanism is a
`data-theme` attribute on `<html>` plus CSS custom properties defined once in
`packages/ui/src/tokens.css` (light defaults in `:root`, overrides in
`[data-theme='dark']`, and a `prefers-color-scheme` media-query fallback for
system mode).

1. **UI chrome colors must use semantic tokens.** Never write raw `#hex` /
   `rgb()` in renderer CSS rules or chrome-related inline styles — reference
   `var(--surface)`, `var(--text)`, `var(--hover)`, etc. from
   `packages/ui/src/tokens.css`. Raw values are allowed only on custom-property
   definition lines (`--x: #...;` — token, accent, or app-scoped variable
   definitions). CI enforces this for new/changed renderer CSS lines
   (`tools/check-theme-colors.mjs`).
2. **Every new token gets both values.** Adding a token means adding it to all
   three blocks in `tokens.css` (light, dark, system-dark fallback).
3. **Accent colors stay per-app.** Each app defines `--accent` /
   `--accent-dark` / `--accent-soft` (and its dark-adjusted values) in its own
   `styles.css`. Shared rules reference `var(--accent)` and inherit the app's
   brand color.
4. **Document content is never re-authored by the theme.** Page surfaces, cell
   fills, slide content, PDF page bitmaps, export/print stylesheets, chart
   palettes, highlight color maps, stamps, and WordArt presets are document
   data: they stay hardcoded, must not reference chrome tokens, and every
   save/export/print path must produce identical output in both themes. A
   Word/Excel-style _dark page_ (Sheets via Univer's `darkMode`, Docs via
   `apps/docs/src/renderer/editor/dark-page.ts`) is a display-time remap only:
   the authored color stays the real declaration, the remapped twin lives in
   a screen-only `--dk-*` / `.page-dark` layer, and print/export never see it.
5. **Canvas-drawn UI affordances go through a constants table.** Konva/canvas
   editing chrome (selection frames, guides, handles) reads from the app's
   canvas color table (e.g. `canvas-colors.ts`) keyed by the current theme —
   no inline hex in draw calls.

## Build gotchas

- App main-process code (`apps/*/src/main`) is compiled into the **shell**
  build. After changing it, rebuild the shell or the change silently does not
  run.
- In dev mode, preload changes require a rebuild — a stale preload leaves the
  renderer blank.
- Workspace packages listed in an app's `dependencies` must also be added to
  the `externalizeDepsPlugin` `exclude` list, or the packaged app crashes on
  launch.
- `useI18n()`'s `t` is not referentially stable; never put it in a hook
  dependency array. Store the key and translate at render time.

## Size, CPU and memory

- Release bundles are minified through `compact()` (`tools/compact-build.ts`),
  wrapped around every section of each `electron.vite.config.ts`. Renderer code
  must not read `constructor.name`: names are shortened there, in release
  builds only. Main processes and the CLI keep theirs (`keepNames`), because
  pdf.js and html2docx depend on them.
- Packing rewrites big bundles to one byte per character
  (`tools/one-byte-js.cjs`). Do not set `esbuild.charset` instead: it makes the
  small language chunks larger.
- An open tab must cost no CPU while nothing changes. Sheets needs two
  adapters for that, both checked by unit tests: `idle-render-loop.ts` (Univer
  otherwise redraws on every frame) and `buffer-on-demand.ts` (Univer's
  `bufferTime` otherwise ticks a hundred times a second). The build fails when
  a Univer upgrade moves the imports the second one replaces.
- Do not warm a hidden view for the next file. The spare Sheets view that did
  so cost 250 MB to save half a second.

## UI strings (i18n)

- Large dictionaries are sharded per locale: `i18n/strings-<domain>.ts` is a
  thin aggregator over `i18n/<domain>/<lang>.ts` (one file per language, `zh`
  defines the key set). Add a new key to `zh.ts` and to every sibling shard;
  the `satisfies Record<keyof typeof zh, string>` on each shard turns a
  missing or extra key into a type error. Never grow the aggregator back into
  a single 19-locale object.

## AI entry points (mandatory)

- The product shows **one** way into AI: the collapsed rail button that expands
  the editing pane. The pane is titled "AI Assistant" and always starts
  collapsed.
- Everything else (ribbon tabs and buttons, context and native menu items, Home
  cards, onboarding, settings sections) is gated on `AI_ENTRY_POINTS_VISIBLE`
  in `packages/i18n/src/ai-entry-points.ts`, currently `false`. Gate any new AI
  control on the same constant; never delete the gated code to hide it.
- One exception, asked for by the owner: the PDF Home tab always shows "PDF to
  Word with AI Assistant" (`pdf2wAi`). It saves the PDF and loads it into
  Home's Pdf2w converter (`PDF_CHANNELS.openInPdf2w`). Do not gate it.
- Hidden features must not strand user data. A redaction mark already in a file
  can still be removed from the context menu while its "hide" item is gone.
- AI settings are reached from the pane's model picker, which opens Settings
  with an AI target. Without a target those sections are not listed.
- Unit tests for a gated control mock the constant to `true`; the shipped state
  is covered by the `ai-entries-hidden` tests. E2E specs for gated controls
  skip on the constant.

## Files outside the document (mandatory)

- **External cache.** Files opened from temp or cache folders are copied to
  `userData/external-cache/<content hash>/<name>` by
  `@dtoffice/electron-utils/external-cache`. A copy is never overwritten: the
  user may have edited it. Always go through that module; do not build the path
  by hand.
- **Recovery copies.** Every recovery copy gets a `<copy>.json` stamp (source
  path plus file identity) from `recovery-copy.ts`, so a renamed or moved
  document still finds its copy. Write, adopt and remove copies only with those
  helpers. Help > Recover Unsaved Files… copies unclaimed ones out and deletes
  nothing.
- **Folder approval.** The bundled CLI/MCP may write only under
  `cliAllowedRoots()`. A write elsewhere asks the user once per folder
  (`apps/shell/src/main/mcp/folder-approval.ts`); the grant lasts until quit.
  Never widen the roots silently to make a call succeed.

## Tables in Docs

- A selection of cells is a `CellSelection`, and its `from`/`to` cover one cell
  only. A command that can act on cells reads `selectionRanges()` from
  `editor/selection-ranges.ts` (or `selection.ranges`), never `from`/`to`. A
  table picked by its handle is a `NodeSelection`.
- Any formatting or structure edit rewrites the whole `w:tbl`. Each cell is
  written over its original bytes, so what the editor does not model survives.
  New paragraph data in a cell must go through `cellParagraphFormat` and
  `cellParagraphModel` (`convert.ts`) and `cellParagraphXml` (`generate.ts`);
  add a case to `apps/docs/tests/table-save-fidelity.test.ts`.
- Cells hold no `docHeading`: a heading there is the paragraph's `styleId`, and
  the style must exist or be defined first (`headingStyleForCells`).
- A page that ends inside a row is drawn by `setPageGaps`: one gap per cell that
  goes on (`resolveSplitRow`), or a gap row put into a nested table by DOM. The
  dashed `page-gap-cut` marker is only the fallback. Code that walks the cells
  or children of a table in the DOM must skip `tr.page-gap` and
  `.page-float-host` (use `cellBlocks`).
- Every rewritten paragraph emits its own comment markers;
  `singleCommentRanges` in `patch.ts` joins them into one range at save.

## Companion apps

- Docs hands the current file to DT Mix by bundle id `vn.mmix.dtmix`
  (`apps/docs/src/main/dt-mix.ts`), after saving it. DT Show uses
  `com.dtoffice.dtshow`.

## Testing notes

- Run unit tests with `npm test -w @dtoffice/<app>`, not `vitest --root`.
- E2E runs the built app: rebuild the touched apps and then the shell first.
- Do not assume a region in tests. The ruler unit follows the machine's region
  (inches only for US, LR, MM), so pick the unit explicitly.
- Tab decorations in Docs are updated by diff (`diffTabDecos`). Rebuilding the
  whole set on each keystroke makes long documents slow to type in.
