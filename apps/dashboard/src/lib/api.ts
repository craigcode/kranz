// Typed fetch wrappers for the Kranz REST protocol (docs/protocol.md).
// Base URL: window.__KRANZ_SERVER__ ?? '' — same-origin by default; the Tauri
// shell injects the variable when the embedded server runs on another port.
//
// Authority (docs/protocol.md "Authority: mutation token"): every POST sends
// the per-serve session token via x-kranz-token. A 401 parks the request on
// the token gate (lib/token.ts) — <TokenPrompt/> collects a pasted token and
// the request retries; cancelling rejects with a clear error.

import { awaitToken, resolveToken } from './token';
import { repoIdFromHash } from './routes';
import type {
  ControlCommand,
  DrainState,
  EscalationMetrics,
  GrantKind,
  MissionEvent,
  MissionHookStatus,
  MissionState,
  MissionSummary,
  MissionStandardsView,
  Outcomes,
  Plan,
  PlanRequestResponse,
  PrHandoff,
  QueueState,
  ReadinessReport,
  RepoSummary,
  SignalsView,
  Ticket,
  TicketSummary,
  TranscriptEntry,
  WorkspaceSummary,
  StandardsWaiverResult,
} from './types';

declare global {
  interface Window {
    __KRANZ_SERVER__?: string;
  }
}

export function serverBase(): string {
  return window.__KRANZ_SERVER__ ?? '';
}

/** http(s) origin used for both fetch and the ws:// URL derivation. */
export function httpOrigin(): string {
  return serverBase() || window.location.origin;
}

export function scopedApiPath(path: string, repoId = repoIdFromHash()): string {
  if (
    repoId === null ||
    path === '/api/repos' ||
    path.startsWith('/api/repos/') ||
    path === '/api/health' ||
    !path.startsWith('/api/')
  ) {
    return path;
  }
  return `/api/repos/${encodeURIComponent(repoId)}${path.slice('/api'.length)}`;
}

/** Error carrying the HTTP status + the server's `{"error":...}` text. */
export class ApiError extends Error {
  readonly status: number;
  /** Preserved even when unknown so new server codes never trigger a legacy
   *  message-based recovery path. */
  readonly code: string | undefined;

  constructor(status: number, message: string, code?: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

/** True for 409 "not hosted" — this mission is being planned from a terminal. */
export function isNotHosted(err: unknown): boolean {
  return err instanceof ApiError && err.status === 409 && (
    err.code === undefined ? /not hosted/i.test(err.message) : err.code === 'mission_not_hosted'
  );
}

/** Older servers used an undifferentiated 409 for pending-plan conflicts. */
export function isStalePlan(err: unknown): boolean {
  return err instanceof ApiError && err.status === 409 && (
    err.code === undefined || err.code === 'stale_plan'
  );
}

/** True for a 401 surfaced by `{ tokenGate: false }` — a token is required
 *  but the caller opted out of parking on the token gate. */
export function isTokenRequired(err: unknown): boolean {
  return err instanceof ApiError && err.status === 401;
}

async function errorFrom(res: Response, fallback: string): Promise<ApiError> {
  let message = fallback;
  let code: string | undefined;
  try {
    const body: unknown = await res.json();
    if (typeof body === 'object' && body !== null) {
      if ('error' in body && typeof body.error === 'string' && body.error !== '') message = body.error;
      // A present but unknown/malformed code must not opt into the legacy
      // prose interpretation. Only an absent field identifies an old server.
      if ('code' in body) code = typeof body.code === 'string' ? body.code : '';
    }
  } catch {
    /* keep the fallback */
  }
  return new ApiError(res.status, message, code);
}

const STALE_SERVE_MESSAGE = 'endpoint unavailable — server restart needed?';

/** Parses a successful response body, guarding against a stale `serve`
 *  returning the SPA's HTML fallback (200 text/html) for an /api route —
 *  `res.json()` would otherwise throw a raw JSON-parse SyntaxError. */
async function parseJsonBody<T>(res: Response): Promise<T> {
  const contentType = res.headers.get('content-type') ?? '';
  const text = await res.text();
  if (!contentType.includes('application/json')) {
    throw new ApiError(res.status, STALE_SERVE_MESSAGE);
  }
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new ApiError(res.status, STALE_SERVE_MESSAGE);
  }
}

interface RequestScope {
  /** Pin all steps of one action to the repository that originated it. */
  repoId?: string | null;
  signal?: AbortSignal;
}

export interface GetJsonOptions extends RequestScope {
  /** false: reject a 401 immediately (see isTokenRequired) instead of parking
   *  on the token gate. For interval-driven background polls only — a poll
   *  tick must never (re)open the TokenPrompt or pile waiters onto the gate.
   *  User-initiated fetches keep the default gate behaviour. */
  tokenGate?: boolean;
}

export async function getJson<T>(path: string, opts?: GetJsonOptions): Promise<T> {
  // Off-loopback serves require the mutation token on GETs too (header or
  // ?token=). Always attach when we have one — loopback ignores it.
  // Capture repository scope once: a token retry after navigation must keep
  // targeting the operation's original repository.
  const requestPath = scopedApiPath(path, opts?.repoId);
  for (;;) {
    opts?.signal?.throwIfAborted();
    const token = resolveToken();
    const headers: Record<string, string> = {};
    if (token !== null) headers['x-kranz-token'] = token;
    const res = await fetch(serverBase() + requestPath, { headers, signal: opts?.signal });
    if (res.status === 401) {
      if (opts?.tokenGate === false) {
        throw await errorFrom(res, `GET ${path} failed: 401 token required`);
      }
      await awaitToken(opts?.signal, token);
      continue;
    }
    if (!res.ok) {
      throw await errorFrom(res, `GET ${path} failed: ${res.status} ${res.statusText}`);
    }
    return parseJsonBody<T>(res);
  }
}

/**
 * POST with the mutation token. On 401 the request waits on the token gate
 * and retries with the newly pasted token (loops until success, a non-401
 * failure, or the user cancels the prompt).
 */
export async function postJson<T>(path: string, body: unknown, scope?: RequestScope): Promise<T> {
  // Same fixed-scope rule as GET: never retarget a parked mutation because
  // the operator selected another repository while entering a token.
  const requestPath = scopedApiPath(path, scope?.repoId);
  for (;;) {
    scope?.signal?.throwIfAborted();
    const token = resolveToken();
    const headers: Record<string, string> = { 'content-type': 'application/json' };
    if (token !== null) headers['x-kranz-token'] = token;
    const res = await fetch(serverBase() + requestPath, {
      method: 'POST',
      headers,
      signal: scope?.signal,
      body: JSON.stringify(body),
    });
    if (res.status === 401) {
      await awaitToken(scope?.signal, token); // clears stale token, then waits for a fresh paste
      continue;
    }
    if (!res.ok) {
      throw await errorFrom(res, `POST ${path} failed: ${res.status} ${res.statusText}`);
    }
    return parseJsonBody<T>(res);
  }
}

/** `GET /api/missions/outcomes` — flight-surgeon outcomes fold (autonomy
 *  ratio, grant-latency distribution, escalation ledger). */
export function getOutcomes(windowDays = 30): Promise<Outcomes> {
  return getJson(`/api/missions/outcomes?windowDays=${encodeURIComponent(windowDays)}`);
}

/** `GET /api/escalation-metrics` — the flight-surgeon console (autonomy split
 *  by outcome, rubber-stamp signal, false greens, escalation ledger). */
export function getEscalationMetrics(): Promise<EscalationMetrics> {
  return getJson('/api/escalation-metrics');
}

export const api = {
  repos(): Promise<RepoSummary[]> {
    return getJson('/api/repos');
  },

  missions(opts?: GetJsonOptions): Promise<MissionSummary[]> {
    return getJson('/api/missions', opts);
  },

  missionState(id: string, opts?: GetJsonOptions): Promise<MissionState> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/state`, opts);
  },

  standards(id: string, opts?: GetJsonOptions): Promise<MissionStandardsView> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/standards`, opts);
  },

  approveStandardsWaiver(
    id: string,
    body: {
      ruleId: string;
      revision: number;
      findingSubject: string;
      candidateId: string;
      reason: string;
      expiresAt: string;
    },
    scope?: RequestScope,
  ): Promise<StandardsWaiverResult> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/standards/waiver`, body, scope);
  },

  workspace(id: string): Promise<WorkspaceSummary> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/workspace`);
  },

  /** The ephemeral hook-signal projection (ticket
   *  `agent-hooks-status-signals`) — hook-derived, never mission state. */
  hookStatus(id: string, opts?: GetJsonOptions): Promise<MissionHookStatus> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/hook-status`, opts);
  },

  events(id: string, since?: number): Promise<MissionEvent[]> {
    const q = since !== undefined ? `?since=${since}` : '';
    return getJson(`/api/missions/${encodeURIComponent(id)}/events${q}`);
  },

  plan(id: string): Promise<Plan> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/plan`);
  },

  planMd(id: string): Promise<{ markdown: string }> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/plan.md`);
  },

  reportMd(id: string, scope?: RequestScope): Promise<{ markdown: string }> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/report.md`, scope);
  },

  reviewPacket(id: string): Promise<{ packet: { missionId: string; throughSeq: number; observedAt: string }; markdown: string }> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/review-packet`);
  },

  diffStat(id: string): Promise<{ diffStat: string; baseSha: string; tip: string }> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/diff-stat`);
  },

  prHandoff(id: string): Promise<PrHandoff> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/pr-handoff`);
  },

  createPr(id: string): Promise<{ url: string }> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/pr-handoff/create`, {});
  },

  readiness(id: string): Promise<ReadinessReport> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/readiness`);
  },

  revisionDiff(id: string): Promise<{
    revision: number;
    instructions: string;
    markdown: string;
    diff: string;
  }> {
    return getJson(`/api/missions/${encodeURIComponent(id)}/revision-diff`);
  },

  transcript(id: string, runId: string): Promise<TranscriptEntry[]> {
    return getJson(
      `/api/missions/${encodeURIComponent(id)}/runs/${encodeURIComponent(runId)}/transcript`,
    );
  },

  health(): Promise<{ ok: boolean; version: string }> {
    return getJson('/api/health');
  },

  async control(id: string, command: ControlCommand): Promise<void> {
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/control`,
      command,
    );
  },

  async requestRevision(id: string, instructions: string): Promise<void> {
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/revise`,
      { instructions },
    );
  },

  async approveRevision(id: string, revision: number): Promise<void> {
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/revision/approve`,
      { revision },
    );
  },

  async rejectRevision(id: string, revision: number): Promise<void> {
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/revision/reject`,
      { revision },
    );
  },

  async answerPermission(id: string, requestId: string, bindingDigest: string, allow: boolean): Promise<void> {
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/permission/answer`,
      { requestId, bindingDigest, allow },
    );
  },

  async approveGrant(
    id: string,
    command: string,
    binding?: { kind?: GrantKind; requestSeq?: number },
  ): Promise<void> {
    const body: { command: string; kind?: GrantKind; requestSeq?: number } = { command };
    if (binding?.kind !== undefined) body.kind = binding.kind;
    if (binding?.requestSeq !== undefined) body.requestSeq = binding.requestSeq;
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/grant/approve`,
      body,
    );
  },

  async denyGrant(
    id: string,
    command: string,
    reason?: string,
    binding?: { kind?: GrantKind; requestSeq?: number },
  ): Promise<void> {
    const body: { command: string; reason?: string; kind?: GrantKind; requestSeq?: number } = {
      command,
    };
    if (reason !== undefined) body.reason = reason;
    if (binding?.kind !== undefined) body.kind = binding.kind;
    if (binding?.requestSeq !== undefined) body.requestSeq = binding.requestSeq;
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/grant/deny`,
      body,
    );
  },

  async answerQuestion(
    id: string,
    questionId: string,
    answer: string,
    option?: number,
  ): Promise<void> {
    const body: { questionId: string; answer: string; option?: number } = {
      questionId,
      answer,
    };
    if (option !== undefined) body.option = option;
    await postJson<{ queued: boolean }>(
      `/api/missions/${encodeURIComponent(id)}/question/answer`,
      body,
    );
  },

  // --- mission lifecycle (server-hosted engine; M2.5) ----------------------

  createMission(goal: string, config?: Record<string, unknown>, scope?: RequestScope): Promise<{ id: string }> {
    const body: { goal: string; config?: Record<string, unknown> } = { goal };
    if (config !== undefined) body.config = config;
    return postJson('/api/missions', body, scope);
  },

  planningTurn(id: string, text: string): Promise<{ reply: string }> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/planning/turn`, { text });
  },

  requestPlan(id: string): Promise<PlanRequestResponse> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/planning/request-plan`, {});
  },

  // --- mission hygiene (web twins of `kranz abandon` / `kranz clean`) ------

  abandonMission(id: string, reason?: string): Promise<{ abandoned: boolean }> {
    return postJson(
      `/api/missions/${encodeURIComponent(id)}/abandon`,
      reason !== undefined ? { reason } : {},
    );
  },

  /** `all` opts in to deleting a Complete mission (they feed cost calibration
   *  and are kept by default — same contract as `kranz clean --all`). */
  deleteMission(id: string, all: boolean): Promise<{ deleted: boolean }> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/delete`, { all });
  },

  approvePending(id: string, planIdentity: string): Promise<{ branch: string; started: boolean }> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/approve-pending`, {
      planIdentity,
      start: false,
    });
  },

  startMission(id: string): Promise<{ running: boolean }> {
    return postJson(`/api/missions/${encodeURIComponent(id)}/start`, {});
  },

  // --- tickets (Pipeline Backlog lens) ---------------------------------------

  tickets(opts?: GetJsonOptions): Promise<TicketSummary[]> {
    return getJson('/api/tickets', opts);
  },

  ticket(slug: string): Promise<Ticket> {
    return getJson(`/api/tickets/${encodeURIComponent(slug)}`);
  },

  createTicket(fields: {
    slug: string;
    title: string;
    goal?: string;
    context?: string;
  }, scope?: RequestScope): Promise<TicketSummary> {
    return postJson('/api/tickets', fields, scope);
  },

  draftTicket(
    slug: string,
    opts?: { consentSignal?: boolean; tracedFromMission?: string },
  ): Promise<{ missionId: string }> {
    const body: Record<string, unknown> = {};
    if (opts?.consentSignal !== undefined) body.consentSignal = opts.consentSignal;
    if (opts?.tracedFromMission !== undefined) body.tracedFromMission = opts.tracedFromMission;
    return postJson(`/api/tickets/${encodeURIComponent(slug)}/draft`, body);
  },

  signals(opts?: GetJsonOptions): Promise<SignalsView> {
    return getJson('/api/signals', opts);
  },

  /** `reviewedMissionId` is the drafted mission whose plan this surface
   *  showed; the server refuses (409) when the ticket has been re-drafted to a
   *  different mission since, so an unseen plan is never queued. */
  approveTicket(
    slug: string,
    force: boolean,
    reviewedMissionId: string | null,
  ): Promise<{ approved: boolean; missionId: string }> {
    const body = reviewedMissionId === null ? { force } : { force, missionId: reviewedMissionId };
    return postJson(`/api/tickets/${encodeURIComponent(slug)}/approve`, body);
  },

  // --- queue (run-the-queue affordance) ------------------------------------

  queue(opts?: GetJsonOptions): Promise<QueueState> {
    return getJson('/api/queue', opts);
  },

  drainQueue(scope?: RequestScope): Promise<DrainState> {
    return postJson('/api/queue/drain', {}, scope);
  },

  // --- delivered stage (gated Merge action) --------------------------------

  /** `acceptBasePolicy` is the digest a `base_policy_changed` refusal named:
   *  sending it back says the operator reviewed the gate suite / allowlist
   *  change on the base branch and accepts exactly that policy. */
  merge(
    id: string,
    acceptBasePolicy?: string,
  ): Promise<{ merged: boolean; commit?: string }> {
    const body = acceptBasePolicy === undefined ? {} : { acceptBasePolicy };
    return postJson(`/api/missions/${encodeURIComponent(id)}/merge`, body);
  },
};
