/**
 * Wire format between the dtoffice CLI and the running DTOffice shell.
 *
 * The shell listens on a local socket (unix socket in userData, named pipe on
 * Windows) and publishes its endpoint plus a per-run token in
 * userData/control.json. One newline-terminated JSON request per connection,
 * one JSON reply. Both sides import this file, so the shapes stay in step.
 */

export const CONTROL_FILE = 'control.json'
/** 2: adds `present` and `show` (a slide show another app drives, e.g. DT Show). */
export const CONTROL_PROTOCOL = 2
export const CONTROL_MAX_REQUEST_BYTES = 64 * 1024

export interface ControlEndpoint {
  protocol: number
  pid: number
  /** unix socket path or `\\.\pipe\...` name */
  endpoint: string
  token: string
}

/** Where to put the caret / selection in an open document; one kind per file type. */
export type ControlTarget =
  | { kind: 'slide'; slide: number; el?: string }
  | { kind: 'block'; block: number }
  | { kind: 'range'; sheet?: string; range: string }
  | { kind: 'page'; page: number }

/**
 * Where a driven slide show goes, in screen points with the origin at the top left
 * of the primary display (Electron's and AppKit-flipped coordinates): `screen` covers
 * the display holding the rectangle, `window` is a borderless window on it.
 */
export interface ShowPlacement {
  mode: 'screen' | 'window'
  x: number
  y: number
  width: number
  height: number
}

export type ShowAction = 'next' | 'prev' | 'goto' | 'stop' | 'state' | 'black' | 'unblack'

/** What `present` and `show` answer: the show's position, 0-based slide index. */
export interface ShowState {
  active: boolean
  slide?: number
  /** slides in the play order (hidden slides skipped) */
  count?: number
  /** past the last slide: the "end of show" screen */
  ended?: boolean
}

export type ControlRequest =
  | { cmd: 'open'; path: string; target?: ControlTarget }
  | { cmd: 'selection'; path: string }
  /** play the presentation in its own show window, starting at `slide` (0-based) */
  | { cmd: 'present'; path: string; slide?: number; placement: ShowPlacement }
  /** steer the show `present` started for this file */
  | { cmd: 'show'; path: string; action: ShowAction; slide?: number }

export interface ControlEnvelope {
  token: string
  request: ControlRequest
}

export type ControlErrorReason =
  | 'target_not_found'
  | 'out_of_range'
  | 'sheet_not_found'
  | 'invalid_argument'
  | 'unsupported'
  | 'file_not_found'
  | 'file_not_open_in_gui'
  | 'app_unavailable'
  | 'app_crashed'

export interface ControlError {
  reason: ControlErrorReason
  message: string
  detail?: Record<string, unknown>
}

export type ControlReply =
  { ok: true; result: Record<string, unknown> } | { ok: false; error: ControlError }

/**
 * What a renderer answers to `window.__genofficeControl(req)`; `not_ready`
 * means the document has not finished loading and the shell should ask again.
 */
export type RendererControlRequest =
  | { cmd: 'goto'; target: ControlTarget }
  | { cmd: 'selection' }
  | { cmd: 'show'; action: ShowAction; slide?: number }

export type RendererControlReply =
  | { status: 'ok'; result: Record<string, unknown> }
  | { status: 'not_ready' }
  | { status: 'error'; error: ControlError }
