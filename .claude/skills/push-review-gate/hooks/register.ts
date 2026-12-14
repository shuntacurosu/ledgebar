import type { Register } from 'claude-code'
import type { RepoRecord } from '../types'

// Gates git push in the repository that holds this plugin. A push passes when every file
// it changes since the upstream matches ci.yml's paths-ignore, or when /pstack:no-comments
// and then /code-review ran after the last push, and the commits since the reviewed HEAD
// touch only those files.

const CI = '.github/workflows/ci.yml'
// The subcommand right after git (and its -C / -c options), outside quoted text: a
// commit message that says "push" is not a push.
const PUSH = /\bgit(?:\s+-[Cc]\s+\S+)*\s+push\b/
const COMMIT = /\bgit(?:\s+-[Cc]\s+\S+)*\s+commit\b/
const unquoted = (command: string) => command.replace(/'[^']*'|"[^"]*"/g, "''")
const SICKO = /(^|:)comment-sicko$/

const REPOS = { plugin: 'push-review-gate', key: 'repos' } as const
const REVIEW_STARTED = { plugin: 'push-review-gate', key: 'reviewStartedAt' } as const
const SICKOS = { plugin: 'push-review-gate', key: 'sickos' } as const

function globToRegExp(glob: string): RegExp {
  let re = ''
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i]!
    if (c === '*' && glob[i + 1] === '*') {
      i++
      if (glob[i + 1] === '/') {
        i++
        re += '(?:.*/)?'
      } else {
        re += '.*'
      }
    } else if (c === '*') {
      re += '[^/]*'
    } else {
      re += /[.+?^${}()|[\]\\]/.test(c) ? '\\' + c : c
    }
  }
  return new RegExp('^' + re + '$')
}

function windowsPath(p: string): string {
  const drive = /^\/([a-zA-Z])(\/|$)/.exec(p)
  return drive ? `${drive[1]!.toUpperCase()}:/${p.slice(3)}` : p
}

function unquote(s: string): string {
  return s.replace(/^'(.*)'$/s, '$1').replace(/^"(.*)"$/s, '$1')
}

const ARG = `('[^']*'|"[^"]*"|[^\\s;&|]+)`

function directoryOf(command: string): string | undefined {
  const dashC = new RegExp(`\\bgit\\s+-C\\s+${ARG}`).exec(command)
  const cd = new RegExp(`(?:^|[;&]\\s*)cd\\s+${ARG}`).exec(command)
  const found = dashC ?? cd
  return found ? windowsPath(unquote(found[1]!)) : undefined
}

async function git($: any, cwd: string, ...args: string[]) {
  const ran = await $.process.run(['git', ...args], { cwd })
  return { ok: ran.exitCode === 0, out: ran.stdout.trim() }
}

async function repoTop($: any, dir?: string): Promise<string | undefined> {
  const top = await git($, dir ?? (await $.session.cwd()), 'rev-parse', '--show-toplevel')
  return top.ok ? top.out : undefined
}

async function ourRepo($: any): Promise<string | undefined> {
  return repoTop($, $.plugin.root)
}

async function exemptPatterns($: any, top: string): Promise<RegExp[]> {
  const list = /paths-ignore:\s*\[([^\]]*)\]/.exec(await $.fs.read(`${top}/${CI}`))
  if (!list) throw new Error(`no paths-ignore in ${CI}`)
  return [...list[1]!.matchAll(/'([^']*)'/g)].map(m => globToRegExp(m[1]!))
}

async function changedFiles($: any, top: string, from: string, to: string) {
  const diff = await git($, top, 'diff', '--name-only', from, to)
  return diff.ok ? diff.out.split('\n').filter(Boolean) : undefined
}

async function readRepos($: any): Promise<Record<string, RepoRecord>> {
  return (await $.state.get(REPOS)).value ?? {}
}

async function updateRepo($: any, top: string, change: (r: RepoRecord) => RepoRecord) {
  const repos = await readRepos($)
  await $.state.set(REPOS, { ...repos, [top]: change(repos[top] ?? {}) }, { lasts: 'transcript' })
}

async function markHere($: any, mark: 'noComments' | 'codeReview', level?: string) {
  const top = await repoTop($)
  if (top === undefined || top !== (await ourRepo($))) return
  const head = await git($, top, 'rev-parse', 'HEAD')
  if (!head.ok) return
  const at = Date.now()
  await updateRepo($, top, r => ({
    ...r,
    [mark]: mark === 'codeReview' ? { head: head.out, at, level: level ?? '?' } : { head: head.out, at },
  }))
}

function why(r: RepoRecord): string | undefined {
  if (r.noComments === undefined || (r.lastPushAt !== undefined && r.noComments.at < r.lastPushAt)) {
    return 'この push の前に /pstack:no-comments を通していません。'
  }
  if (r.codeReview === undefined || r.codeReview.at < r.noComments.at) {
    return '/pstack:no-comments のあとに /code-review を通していません。'
  }
  return undefined
}

async function verdict($: any, command: string): Promise<{ deny?: string; top?: string }> {
  const top = await repoTop($, directoryOf(command))
  if (top === undefined || top !== (await ourRepo($))) return {}
  const exempt = await exemptPatterns($, top)
  const isExempt = (files: string[]) => files.every(f => exempt.some(re => re.test(f)))
  const gate = 'push-review-gate'

  if (COMMIT.test(unquoted(command))) {
    return { deny: `${gate}: commit と push を 1 つのコマンドにしないでください。push する中身を確かめられません。commit を先に実行し、push は別のコマンドにしてください。` }
  }
  const upstream = await git($, top, 'rev-parse', '--abbrev-ref', '@{u}')
  if (!upstream.ok) {
    return { deny: `${gate}: 今のブランチに upstream がないので、push する範囲がわかりません。` }
  }
  const pushed = await changedFiles($, top, upstream.out, 'HEAD')
  if (pushed === undefined) return { deny: `${gate}: git diff ${upstream.out} HEAD が失敗しました。` }
  if (isExempt(pushed)) return { top }

  const r = (await readRepos($))[top] ?? {}
  const range = `${upstream.out}..HEAD`
  const missing = why(r)
  if (missing) return { deny: `${gate}: ${missing} 範囲は ${range}（${pushed.length} ファイル）。` }

  const reviewed = r.codeReview!.head
  const head = await git($, top, 'rev-parse', 'HEAD')
  if (head.out !== reviewed) {
    const isAncestor = (await $.process.run(['git', 'merge-base', '--is-ancestor', reviewed, 'HEAD'], { cwd: top })).exitCode === 0
    const since = isAncestor ? await changedFiles($, top, reviewed, 'HEAD') : undefined
    if (since === undefined || !isExempt(since)) {
      return { deny: `${gate}: /code-review のあと（${reviewed.slice(0, 7)} から）コードが変わりました。/pstack:no-comments と /code-review をもう一度通してください。範囲は ${range}。` }
    }
  }
  return { top }
}

async function guardPush($: any, e: { command: string }, next: (e: any) => Promise<any>) {
  if (!PUSH.test(unquoted(e.command))) return next(e)
  const { deny, top } = await verdict($, e.command)
  if (deny !== undefined) return { deny }
  const ran = await next(e)
  const isDryRun = /\s(--dry-run|-n)(\s|$)/.test(e.command)
  if (top !== undefined && !isDryRun && ran.deny === undefined && ran.isError !== true) {
    await updateRepo($, top, r => ({ ...r, lastPushAt: Date.now() }))
  }
  return ran
}

export const register: Register = on => {
  on('tool.call', { tool: 'Bash' }, guardPush).catch(($, e, next) =>
    next.called ? next(e) : { deny: 'push-review-gate: 判定に失敗しました。' },
  )
  on('tool.call', { tool: 'PowerShell' }, guardPush).catch(($, e, next) =>
    next.called ? next(e) : { deny: 'push-review-gate: 判定に失敗しました。' },
  )

  on('agent.spawn', async ($, e, next) => {
    const started = await next(e)
    if (SICKO.test(e.subagentType) && started.agentId !== undefined) {
      const { value = [] } = await $.state.get(SICKOS)
      await $.state.set(SICKOS, [...value, started.agentId])
    }
    return started
  }).catch(($, e, next) => next(e))

  // /code-review runs as a forked agent and may end without calling ReportFindings
  // (it answers "(none)" when nothing survives), so its own turn's end is the mark.
  on('turn.complete', async ($, e, next) => {
    const done = await next(e)
    if (e.agentId !== undefined && e.reason === 'answer') {
      const { value = [] } = await $.state.get(SICKOS)
      if (value.includes(e.agentId)) {
        await $.state.set(SICKOS, value.filter(id => id !== e.agentId))
        await markHere($, 'noComments')
      }
      const agent = (await $.agent.list()).find(a => a.id === e.agentId)
      const review = agent && /^\/code-review\b(?:\s+(low|medium|high|xhigh|max)\b)?/.exec(agent.description)
      if (review) await markHere($, 'codeReview', review[1] ?? 'default')
    }
    return done
  })

  on('skill.prompt', { skill: 'code-review' }, async ($, e, next) => {
    await $.state.set(REVIEW_STARTED, Date.now())
    return next(e)
  })

  on('tool.call', { tool: 'ReportFindings' }, async ($, e, next) => {
    const ran = await next(e)
    const { value: started = 0 } = await $.state.get(REVIEW_STARTED)
    if (started > 0 && ran.deny === undefined) {
      await $.state.set(REVIEW_STARTED, 0)
      await markHere($, 'codeReview', e.level)
    }
    return ran
  }).catch(($, e, next) => next(e))

  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'review-gate', description: 'push-review-gate の記録を表示する' })
    return next(e)
  })

  on('command.run', { command: 'review-gate' }, async $ => {
    const repos = await readRepos($)
    const time = (t?: number) => (t ? new Date(t).toLocaleString() : 'なし')
    const lines = Object.entries(repos).map(([top, r]) =>
      [
        top,
        `  no-comments: ${r.noComments ? `${r.noComments.head.slice(0, 7)} ${time(r.noComments.at)}` : 'なし'}`,
        `  code-review: ${r.codeReview ? `${r.codeReview.head.slice(0, 7)} ${r.codeReview.level} ${time(r.codeReview.at)}` : 'なし'}`,
        `  last push:   ${time(r.lastPushAt)}`,
        `  判定: ${why(r) ?? 'push できる（HEAD がレビュー後にコードを変えていなければ）'}`,
      ].join('\n'),
    )
    return { text: lines.length ? lines.join('\n') : 'まだ記録がありません。' }
  })
}
