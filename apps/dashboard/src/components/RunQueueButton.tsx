// The "Run queue" affordance (docs/scoping/pipeline-view.md "simple lists,
// easy buttons — one obvious action"): drains the per-repo queue over the
// hosted REST endpoints. Deliberately not named "Approve" (plan consent) or
// "Queue" (ticket-queueing, per D-A) — this triggers the drain/claim/skip
// loop itself.

import { useEffect, useRef, useState } from 'react';
import { api, ApiError, isTokenRequired } from '../lib/api';
import { useKranzStore } from '../lib/store';
import { useRouteAction } from '../lib/useRouteAction';
import type { QueueState } from '../lib/types';

const POLL_MS = 3000;

export function RunQueueButton() {
  const repoId = useKranzStore((s) => s.repoId);
  return <RepoRunQueueButton key={repoId ?? '__default__'} repoId={repoId} />;
}

function RepoRunQueueButton({ repoId }: { repoId: string | null }) {
  const startDrain = useRouteAction();
  const activeDrain = useRef<object | null>(null);
  const [queue, setQueue] = useState<QueueState | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Off-loopback 401 on the poll: passive status, never the TokenPrompt. */
  const [tokenRequired, setTokenRequired] = useState(false);
  /** True while the drain POST is in flight (guards double-click). */
  const [draining, setDraining] = useState(false);

  useEffect(() => {
    const controller = new AbortController();
    const refresh = () => {
      // Polls must not reopen a dismissed token prompt.
      void api.queue({ tokenGate: false, repoId, signal: controller.signal })
        .then((state) => {
          if (controller.signal.aborted) return;
          setQueue(state);
          setTokenRequired(false);
        })
        .catch((err: unknown) => {
          // Keep the last known state and retry on the next tick.
          if (!controller.signal.aborted && isTokenRequired(err)) setTokenRequired(true);
        });
    };
    refresh();
    const timer = window.setInterval(refresh, POLL_MS);
    return () => {
      controller.abort();
      activeDrain.current = null;
      window.clearInterval(timer);
    };
  }, [repoId]);

  const onClick = async () => {
    const drainAction = startDrain();
    if (!drainAction) return;
    activeDrain.current = drainAction;
    setError(null);
    setDraining(true);
    try {
      const drain = await api.drainQueue(drainAction.scope);
      if (!drainAction.current()) return;
      // Prefer the host's live drain; if the immediate poll still lags and
      // reports idle/empty, keep the drain we just received so the button
      // stays disabled through the race window.
      try {
        const state = await api.queue(drainAction.scope);
        if (!drainAction.current()) return;
        setQueue({
          ...state,
          drain: state.drain.live ? state.drain : drain,
        });
        setTokenRequired(false);
      } catch {
        if (!drainAction.current()) return;
        setQueue((q) =>
          q === null ? { entries: [], busyWith: null, drain } : { ...q, drain },
        );
      }
    } catch (err: unknown) {
      if (!drainAction.current()) return;
      setError(err instanceof ApiError ? err.message : String(err));
    } finally {
      drainAction.finish();
      if (activeDrain.current === drainAction) {
        activeDrain.current = null;
        setDraining(false);
      }
    }
  };

  const count = queue?.entries.length ?? 0;
  const live = queue?.drain.live ?? false;
  const empty = queue !== null && count === 0;
  const disabled = live || empty || draining;
  const front = queue?.entries[0];
  const frontReadiness = front?.readiness;
  const parkedN = queue?.drain.parked?.length ?? 0;

  let status: string;
  if (tokenRequired) {
    status = 'token required';
  } else if (live) {
    const id = queue?.drain.currentMissionId;
    status = id !== null && id !== undefined ? `Draining… ${id}` : 'Draining…';
  } else if (empty) {
    status = parkedN > 0 ? `queue empty · ${parkedN} parked` : 'queue empty';
  } else {
    const readyBit =
      frontReadiness !== undefined
        ? ` · front ${frontReadiness.overall}${
            frontReadiness.roles.some((r) => r.status !== 'ok' && r.status !== 'meterless')
              ? ` (${frontReadiness.roles.find((r) => r.status !== 'ok' && r.status !== 'meterless')?.nextAction ?? ''})`
              : ''
          }`
        : '';
    status = `${count} queued${readyBit}`;
  }

  return (
    <div className="run-queue">
      <button type="button" className="btn-small run-queue-btn" disabled={disabled} onClick={() => void onClick()}>
        Run queue
      </button>
      <span className="dim run-queue-status">{status}</span>
      {frontReadiness !== undefined &&
        frontReadiness.warnings.length > 0 &&
        !live &&
        !empty && (
          <div className="dim run-queue-readiness" title={frontReadiness.warnings.join('\n')}>
            readiness: {frontReadiness.overall}
          </div>
        )}
      {error !== null && (
        <div className="picker-error" role="alert">
          {error}
        </div>
      )}
    </div>
  );
}
