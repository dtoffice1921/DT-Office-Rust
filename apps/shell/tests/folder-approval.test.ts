import { describe, expect, it, vi } from 'vitest'

import type { CliRunOutcome, CliRunner } from '../src/main/mcp/cli-runner'
import {
  approvalScope,
  createFolderApprovals,
  withFolderApproval,
} from '../src/main/mcp/folder-approval'

const refused = (path: string, purpose = 'write'): CliRunOutcome => ({
  ok: false,
  code: 2,
  stdout: '',
  stderr: '',
  json: {
    status: 'error',
    command: 'create',
    code: 2,
    error: 'outside_allowed_roots',
    message: `refusing to ${purpose}`,
    detail: { path, purpose },
  },
})
const done: CliRunOutcome = {
  ok: true,
  code: 0,
  stdout: '',
  stderr: '',
  json: { status: 'ok', command: 'create', summary: 'created' },
}

describe('approvalScope', () => {
  it('is the folder, or the file alone where the folder would open up too much', () => {
    expect(approvalScope('/work/exams/a.docx', '/home/me')).toBe('/work/exams')
    expect(approvalScope('/home/me/a.docx', '/home/me')).toBe('/home/me/a.docx')
    expect(approvalScope('/a.docx', '/home/me')).toBe('/a.docx')
  })
})

describe('withFolderApproval', () => {
  /** a CLI that refuses every path outside the approved roots, as the real one does */
  function setup(paths: string[], ask: (scope: string) => boolean) {
    const asked = vi.fn(async ({ scope }: { scope: string }) => ask(scope))
    const approvals = createFolderApprovals(asked)
    const run = vi.fn(async () => {
      const outside = paths.find((p) => !approvals.roots().some((r) => p.startsWith(r)))
      return outside ? refused(outside) : done
    })
    return { asked, run, runner: withFolderApproval({ run } as CliRunner, approvals) }
  }

  it('runs the command again after a yes, and does not ask about the folder twice', async () => {
    const { asked, run, runner } = setup(['/work/a.docx'], () => true)
    expect((await runner.run(['create'])).ok).toBe(true)
    expect(run).toHaveBeenCalledTimes(2)
    expect((await runner.run(['create'])).ok).toBe(true)
    expect(asked).toHaveBeenCalledTimes(1)
  })

  it('asks once per folder when a command names files in several', async () => {
    const { asked, runner } = setup(['/one/a.docx', '/two/b.docx'], () => true)
    expect((await runner.run(['merge'])).ok).toBe(true)
    expect(asked.mock.calls.map(([r]) => r.scope)).toEqual(['/one', '/two'])
  })

  it('returns the refusal after a no, without asking again at once', async () => {
    const { asked, run, runner } = setup(['/work/a.docx'], () => false)
    expect((await runner.run(['create'])).ok).toBe(false)
    expect((await runner.run(['create'])).ok).toBe(false)
    expect(asked).toHaveBeenCalledTimes(1)
    expect(run).toHaveBeenCalledTimes(2)
  })

  it('leaves other failures alone', async () => {
    const asked = vi.fn(async () => true)
    const failure: CliRunOutcome = { ok: false, code: 2, stdout: '', stderr: 'no such file' }
    const run = vi.fn(async () => failure)
    const runner = withFolderApproval({ run }, createFolderApprovals(asked))
    expect(await runner.run(['create'])).toBe(failure)
    expect(asked).not.toHaveBeenCalled()
  })
})

describe('createFolderApprovals', () => {
  it('answers no when nobody does, puts the question up once, and honours a late yes', async () => {
    let answer: (yes: boolean) => void = () => {}
    const ask = vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve)))
    const approvals = createFolderApprovals(ask, { waitMs: 5 })
    const both = [
      approvals.request('/work/a.docx', 'write'),
      approvals.request('/work/b.docx', 'read'),
    ]
    expect(await Promise.all(both)).toEqual([false, false])
    expect(ask).toHaveBeenCalledTimes(1)
    answer(true)
    await vi.waitFor(() => expect(approvals.roots()).toEqual(['/work']))
    expect(await approvals.request('/work/a.docx', 'write')).toBe(true)
  })

  it('asks again a while after a no', async () => {
    let now = 0
    const ask = vi.fn(async () => false)
    const approvals = createFolderApprovals(ask, { now: () => now })
    await approvals.request('/work/a.docx', 'write')
    now = 61_000
    await approvals.request('/work/a.docx', 'write')
    expect(ask).toHaveBeenCalledTimes(2)
  })
})
