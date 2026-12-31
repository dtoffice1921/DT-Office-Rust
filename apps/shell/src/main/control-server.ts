import { createHash, randomBytes, timingSafeEqual } from 'node:crypto'
import { chmodSync, unlinkSync, writeFileSync } from 'node:fs'
import { createServer, type Server, type Socket } from 'node:net'
import { join } from 'node:path'
import {
  CONTROL_FILE,
  CONTROL_MAX_REQUEST_BYTES,
  CONTROL_PROTOCOL,
  type ControlEndpoint,
  type ControlEnvelope,
  type ControlReply,
  type ControlRequest,
  type ShowAction,
  type ShowPlacement,
} from '@dtoffice/cli/control-protocol'

/**
 * Local request/reply channel for the dtoffice CLI (`open --slide`,
 * `selection`). Security model: the socket lives in userData (per-user
 * directory, 0600 on POSIX; a per-user named pipe on Windows), every request
 * must carry the random token from userData/control.json (0600), one request
 * per connection, 64 KB cap, and the only commands are "show this spot", "read
 * the selection" and "play / steer a slide show of this file" — nothing writes a
 * file or runs code from the request.
 */
export type ControlHandler = (request: ControlRequest) => Promise<ControlReply>

export interface ControlServer {
  endpoint: ControlEndpoint
  close(): void
}

export function controlEndpointPath(userData: string): string {
  if (process.platform === 'win32') {
    const hash = createHash('sha1').update(userData).digest('hex').slice(0, 16)
    return `\\\\.\\pipe\\genoffice-control-${hash}`
  }
  return join(userData, 'control.sock')
}

export function parseEnvelope(line: string): ControlEnvelope | null {
  let raw: unknown
  try {
    raw = JSON.parse(line)
  } catch {
    return null
  }
  if (!raw || typeof raw !== 'object') return null
  const env = raw as Partial<ControlEnvelope>
  if (typeof env.token !== 'string' || !env.request || typeof env.request !== 'object') return null
  const req = env.request as Partial<ControlRequest> & Record<string, unknown>
  if (typeof req.path !== 'string') return null
  switch (req.cmd) {
    case 'open':
    case 'selection':
      return env as ControlEnvelope
    case 'present':
      return validSlide(req.slide) && validPlacement(req.placement)
        ? (env as ControlEnvelope)
        : null
    case 'show':
      return typeof req.action === 'string' &&
        (SHOW_ACTIONS as readonly string[]).includes(req.action) &&
        validSlide(req.slide)
        ? (env as ControlEnvelope)
        : null
    default:
      return null
  }
}

const SHOW_ACTIONS: readonly ShowAction[] = [
  'next',
  'prev',
  'goto',
  'stop',
  'state',
  'black',
  'unblack',
]

function validSlide(slide: unknown): boolean {
  return slide === undefined || (Number.isInteger(slide) && (slide as number) >= 0)
}

function validPlacement(p: unknown): boolean {
  if (!p || typeof p !== 'object') return false
  const { mode, x, y, width, height } = p as Partial<ShowPlacement>
  const finite = (n: unknown) => typeof n === 'number' && Number.isFinite(n)
  return (
    (mode === 'screen' || mode === 'window') &&
    finite(x) &&
    finite(y) &&
    finite(width) &&
    finite(height) &&
    (width as number) >= 1 &&
    (height as number) >= 1
  )
}

function tokenMatches(given: string, expected: string): boolean {
  const a = Buffer.from(given)
  const b = Buffer.from(expected)
  return a.length === b.length && timingSafeEqual(a, b)
}

export function startControlServer(
  userData: string,
  handler: ControlHandler,
): Promise<ControlServer> {
  const endpoint = controlEndpointPath(userData)
  const token = randomBytes(24).toString('hex')
  const file = join(userData, CONTROL_FILE)
  if (process.platform !== 'win32') {
    try {
      unlinkSync(endpoint)
    } catch {}
  }
  const server: Server = createServer((socket) => serve(socket, token, handler))
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(endpoint, () => {
      server.removeListener('error', reject)
      server.on('error', () => {})
      if (process.platform !== 'win32') {
        try {
          chmodSync(endpoint, 0o600)
        } catch {}
      }
      const info: ControlEndpoint = {
        protocol: CONTROL_PROTOCOL,
        pid: process.pid,
        endpoint,
        token,
      }
      writeFileSync(file, JSON.stringify(info), { mode: 0o600 })
      resolve({
        endpoint: info,
        close() {
          server.close()
          try {
            unlinkSync(file)
          } catch {}
          if (process.platform !== 'win32') {
            try {
              unlinkSync(endpoint)
            } catch {}
          }
        },
      })
    })
  })
}

/** a client that connects has this long to send its request */
const REQUEST_WAIT_MS = 30_000
/**
 * An idle socket while the request is being answered is not a dead one: `present`
 * waits for the editor and then for its show window (20 s each), and DT Show
 * listens for 60 s.
 */
const ANSWER_WAIT_MS = 75_000

function serve(socket: Socket, token: string, handler: ControlHandler): void {
  let buffer = ''
  let done = false
  const finish = (reply: ControlReply | null) => {
    if (done) return
    done = true
    if (reply) socket.end(JSON.stringify(reply) + '\n')
    else socket.destroy()
  }
  socket.setEncoding('utf8')
  socket.setTimeout(REQUEST_WAIT_MS, () => finish(null))
  socket.on('error', () => finish(null))
  socket.on('data', (chunk: string) => {
    if (done) return
    buffer += chunk
    if (buffer.length > CONTROL_MAX_REQUEST_BYTES) return finish(null)
    const nl = buffer.indexOf('\n')
    if (nl < 0) return
    const envelope = parseEnvelope(buffer.slice(0, nl))
    if (!envelope || !tokenMatches(envelope.token, token)) return finish(null)
    socket.setTimeout(ANSWER_WAIT_MS)
    handler(envelope.request).then(finish, (err: unknown) =>
      finish({
        ok: false,
        error: {
          reason: 'app_unavailable',
          message: err instanceof Error ? err.message : String(err),
        },
      }),
    )
  })
}
