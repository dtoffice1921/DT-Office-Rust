import { homedir } from 'node:os'
import { dirname, parse, resolve } from 'node:path'

import type { CliRunner, CliRunOutcome } from './cli-runner'

/**
 * The bundled CLI only touches the folders the user works in with DTOffice
 * (`DTOFFICE_ALLOWED_ROOTS`). A file anywhere else is not refused outright: the
 * user is asked about its folder, and a yes holds until the app quits.
 */

export interface FolderRequest {
  /** what a yes opens up: the file's folder, or the file alone right under home or a drive */
  scope: string
  path: string
  purpose: 'read' | 'write'
}

export interface FolderApprovals {
  /** folders (or single files) allowed so far */
  roots(): string[]
  /** a yes or no from the user; no answer within the wait counts as no for this call */
  request(path: string, purpose: 'read' | 'write'): Promise<boolean>
}

/** MCP clients commonly give a call 60 s: answer them before they stop listening */
export const APPROVAL_WAIT_MS = 50_000
/** an agent that retries at once must not put the same question up again */
const DENIED_FOR_MS = 60_000
/** one command can name several files in different folders */
const MAX_REQUESTS_PER_RUN = 5

export function approvalScope(path: string, home: string = homedir()): string {
  const file = resolve(path)
  const folder = dirname(file)
  return folder === resolve(home) || folder === parse(folder).root ? file : folder
}

export function createFolderApprovals(
  ask: (request: FolderRequest) => Promise<boolean>,
  { waitMs = APPROVAL_WAIT_MS, now = Date.now }: { waitMs?: number; now?: () => number } = {},
): FolderApprovals {
  const allowed = new Set<string>()
  const deniedAt = new Map<string, number>()
  const open = new Map<string, Promise<boolean>>()
  return {
    roots: () => [...allowed],
    async request(path, purpose) {
      const scope = approvalScope(path)
      if (allowed.has(scope)) return true
      if (now() - (deniedAt.get(scope) ?? -Infinity) < DENIED_FOR_MS) return false
      let answer = open.get(scope)
      if (!answer) {
        answer = ask({ scope, path, purpose })
          .catch(() => false)
          .then((yes) => {
            open.delete(scope)
            if (yes) allowed.add(scope)
            else deniedAt.set(scope, now())
            return yes
          })
        open.set(scope, answer)
      }
      // The question stays up past the wait: a later yes serves the next call
      let timer: NodeJS.Timeout | undefined
      const timedOut = new Promise<boolean>((done) => {
        timer = setTimeout(() => done(false), waitMs)
      })
      try {
        return await Promise.race([answer, timedOut])
      } finally {
        clearTimeout(timer)
      }
    },
  }
}

function refusedFile(outcome: CliRunOutcome): { path: string; purpose: 'read' | 'write' } | null {
  const json = outcome.json
  if (json?.status !== 'error' || json.error !== 'outside_allowed_roots') return null
  const { path, purpose } = json.detail ?? {}
  if (typeof path !== 'string') return null
  return { path, purpose: purpose === 'read' ? 'read' : 'write' }
}

/** Run a command again once the user allowed the folder it was refused. */
export function withFolderApproval(runner: CliRunner, approvals: FolderApprovals): CliRunner {
  return {
    async run(args, options) {
      let outcome = await runner.run(args, options)
      for (let i = 0; i < MAX_REQUESTS_PER_RUN; i++) {
        const refused = refusedFile(outcome)
        if (!refused || !(await approvals.request(refused.path, refused.purpose))) break
        outcome = await runner.run(args, options)
      }
      return outcome
    },
  }
}
