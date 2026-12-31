/**
 * DT Office keeps one way into the assistant: the "Expand the AI editing pane"
 * rail beside the document. Every other AI entry (ribbon groups, quick access
 * buttons, selection popups, menu items, Home cards, settings pages) is hidden
 * while this is false, in every app.
 *
 * One switch instead of deleted code: the entries come from upstream, which
 * keeps changing them, and a merge must not bring them back unnoticed. Set it to
 * true to show them all again.
 *
 * It lives here because both the main processes (native menus) and the
 * renderers read it, and this is the package all of them bundle.
 */
export const AI_ENTRY_POINTS_VISIBLE: boolean = false
