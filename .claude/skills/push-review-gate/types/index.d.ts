export type Mark = { head: string; at: number }

export type RepoRecord = {
  noComments?: Mark
  codeReview?: Mark & { level: string }
  lastPushAt?: number
}

declare module 'claude-code' {
  interface PluginState {
    'push-review-gate': {
      repos: Record<string, RepoRecord>
      reviewStartedAt: number
      sickos: string[]
    }
  }
}
