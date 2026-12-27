import type { GrantDecision, KranzApi, MissionState, MissionSummary, RepoSummary } from './contracts'

const TOKEN_KEY = 'kranz-even-g2-mutation-token'

let cachedToken: string | null = null

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message)
    this.name = 'ApiError'
  }
}

export function setMutationToken(token: string): void {
  const trimmed = token.trim()
  cachedToken = trimmed !== '' ? trimmed : null
  try {
    if (cachedToken === null) {
      sessionStorage.removeItem(TOKEN_KEY)
    } else {
      sessionStorage.setItem(TOKEN_KEY, cachedToken)
    }
  } catch {
    // Privacy modes can disable storage. Keep the in-memory copy.
  }
}

export function clearMutationToken(): void {
  cachedToken = null
  try {
    sessionStorage.removeItem(TOKEN_KEY)
  } catch {
    // Privacy modes can disable storage.
  }
}

export function mutationToken(): string | null {
  if (cachedToken !== null) return cachedToken
  try {
    const stored = sessionStorage.getItem(TOKEN_KEY)
    if (stored && stored.trim() !== '') {
      cachedToken = stored.trim()
      return cachedToken
    }
    return null
  } catch {
    return null
  }
}

async function responseError(response: Response): Promise<ApiError> {
  let detail = `${response.status} ${response.statusText}`
  try {
    const value = (await response.json()) as { error?: unknown }
    if (typeof value.error === 'string' && value.error !== '') detail = value.error
  } catch {
    // Preserve the HTTP fallback for non-JSON proxy/server failures.
  }
  return new ApiError(response.status, detail)
}

export class HttpKranzApi implements KranzApi {
  private selectedRepoPromise: Promise<RepoSummary> | null = null

  constructor(
    private readonly fetchImpl: typeof fetch = fetch,
    private readonly base = '',
    private readonly preferredRepoId?: string,
  ) {}

  private async json<T>(path: string, init?: RequestInit): Promise<T> {
    const headers = new Headers(init?.headers)
    const authority = mutationToken()
    if (authority !== null) headers.set('x-kranz-token', authority)
    const response = await this.fetchImpl(`${this.base}${path}`, {
      ...init, headers, signal: AbortSignal.timeout(8_000), redirect: 'error',
    })
    if (!response.ok) {
      if (response.status === 401 && mutationToken() === authority) clearMutationToken()
      throw await responseError(response)
    }
    const contentType = response.headers.get('content-type') ?? ''
    if (!contentType.includes('application/json')) {
      throw new ApiError(response.status, 'Kranz returned a non-JSON response')
    }
    return (await response.json()) as T
  }

  private async post(path: string, body: unknown): Promise<void> {
    await this.json(path, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    })
  }

  private selectedRepo(): Promise<RepoSummary> {
    if (this.selectedRepoPromise === null) {
      const discovery = this.json<RepoSummary[]>('/api/repos').then((repos) => {
        const healthy = repos.filter((repo) => repo.status === 'healthy')
        const preferred = this.preferredRepoId
          ? repos.find((repo) => repo.id === this.preferredRepoId)
          : undefined
        if (this.preferredRepoId && preferred?.status !== 'healthy') {
          throw new Error(`Requested Kranz repository '${this.preferredRepoId}' is unavailable`)
        }
        const pinned = healthy.filter((repo) => repo.pinned)
        const selected =
          preferred ??
          healthy.find((repo) => repo.isDefault) ??
          (healthy.length === 1 ? healthy[0] : undefined) ??
          (pinned.length === 1 ? pinned[0] : undefined)
        if (!selected) {
          if (healthy.length === 0) throw new Error('No healthy Kranz repository is available')
          throw new Error('Multiple healthy Kranz repositories; add ?repo=<id> to choose one')
        }
        return selected
      })
      this.selectedRepoPromise = discovery.catch((error: unknown) => {
        this.selectedRepoPromise = null
        throw error
      })
    }
    return this.selectedRepoPromise
  }

  private async repoPrefix(): Promise<string> {
    return `/api/repos/${encodeURIComponent((await this.selectedRepo()).id)}`
  }

  async listMissions(): Promise<MissionSummary[]> {
    const repo = await this.selectedRepo()
    const missions = await this.json<MissionSummary[]>(
      `/api/repos/${encodeURIComponent(repo.id)}/missions`,
    )
    return missions.map((mission) => ({
      ...mission,
      repoId: repo.id,
      repoDisplayName: repo.displayName,
    }))
  }

  async missionState(id: string): Promise<MissionState> {
    return this.json(`${await this.repoPrefix()}/missions/${encodeURIComponent(id)}/state`)
  }

  async approveGrant(id: string, grant: GrantDecision): Promise<void> {
    return this.post(`${await this.repoPrefix()}/missions/${encodeURIComponent(id)}/grant/approve`, grant)
  }

  async denyGrant(id: string, grant: GrantDecision, reason: string): Promise<void> {
    return this.post(`${await this.repoPrefix()}/missions/${encodeURIComponent(id)}/grant/deny`, {
      ...grant,
      reason,
    })
  }

  async answerQuestion(
    id: string,
    questionId: string,
    answer: string,
    option: number,
  ): Promise<void> {
    return this.post(`${await this.repoPrefix()}/missions/${encodeURIComponent(id)}/question/answer`, {
      questionId,
      answer,
      option,
    })
  }
}
