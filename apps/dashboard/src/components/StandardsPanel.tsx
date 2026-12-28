import { useEffect, useState } from 'react';
import { api, ApiError } from '../lib/api';
import { hasAmbiguous, sizeNote, visible } from '../lib/presentation';
import { useKranzStore } from '../lib/store';
import { useRouteAction } from '../lib/useRouteAction';
import type {
  MissionStandardsView,
  StandardsWaiverCandidate,
} from '../lib/types';

function defaultExpiry(): string {
  const date = new Date(Date.now() + 7 * 24 * 60 * 60 * 1000);
  const local = new Date(date.getTime() - date.getTimezoneOffset() * 60_000);
  return local.toISOString().slice(0, 16);
}

// One path per line: a line break inside a path would read as a second path.
function visiblePath(path: string): string {
  return visible(path).replace(/\n/g, '\\u000a');
}

export function StandardsPanel() {
  const missionId = useKranzStore((state) => state.missionId);
  const repoId = useKranzStore((state) => state.repoId);
  return missionId === null ? null : (
    <MissionStandards key={JSON.stringify([repoId, missionId])} missionId={missionId} />
  );
}

function MissionStandards({ missionId }: { missionId: string }) {
  const lastSeq = useKranzStore((state) => state.state?.lastSeq ?? 0);
  const [view, setView] = useState<MissionStandardsView | null>(null);
  const [selected, setSelected] = useState<StandardsWaiverCandidate | null>(null);
  const startApproval = useRouteAction(selected?.candidateId);
  const [reason, setReason] = useState('');
  const [expires, setExpires] = useState(defaultExpiry);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recorded, setRecorded] = useState<string | null>(null);

  const [refreshCount, setRefreshCount] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    void api.standards(missionId, { tokenGate: false, signal: controller.signal })
      .then((next) => { if (!controller.signal.aborted) setView(next); })
      .catch(() => { /* Retain the latest complete projection. */ });
    return () => controller.abort();
  }, [missionId, lastSeq, refreshCount]);

  const candidates = (view?.waiverCandidates ?? []).filter((candidate) =>
    /^[a-f0-9]{64}$/.test(candidate.candidateId),
  );
  if (selected && !candidates.some((candidate) =>
    candidate.candidateId === selected.candidateId &&
    candidate.runId === selected.runId &&
    candidate.findingEvidence === selected.findingEvidence
  )) {
    setSelected(null);
    setReason('');
    setExpires(defaultExpiry());
    setError('The waiver evidence changed. Review the current finding before approving.');
  }

  const rows = view?.coverage?.rules ?? [];
  const counts = new Map<string, number>();
  for (const row of rows) counts.set(row.disposition, (counts.get(row.disposition) ?? 0) + 1);

  const approveWaiver = async () => {
    if (selected === null) return;
    if (reason.trim() === '' || expires === '') {
      setError('Reason and expiry are required.');
      return;
    }
    const approval = startApproval();
    if (!approval) return;
    setSubmitting(true);
    setError(null);
    setRecorded(null);
    try {
      const result = await api.approveStandardsWaiver(missionId, {
        candidateId: selected.candidateId,
        ruleId: selected.rule.id,
        revision: selected.rule.revision,
        findingSubject: selected.findingSubject,
        reason: reason.trim(),
        expiresAt: new Date(expires).toISOString(),
      }, approval.scope);
      if (!approval.current()) return;
      setRecorded(
        `Waiver seq ${result.seq} recorded for ${result.rule.id} r${result.rule.revision}; diff sha256:${result.diffDigest}.`,
      );
      setSelected(null);
      setReason('');
      setRefreshCount((count) => count + 1);
    } catch (cause: unknown) {
      if (!approval.current()) return;
      if (cause instanceof ApiError && cause.status === 409) {
        setSelected(null);
        setReason('');
        setExpires(defaultExpiry());
        setRefreshCount((count) => count + 1);
      }
      setError(cause instanceof ApiError ? cause.message : String(cause));
    } finally {
      approval.finish();
      setSubmitting(false);
    }
  };

  if (view === null || (view.manifest === undefined && view.coverage === undefined)) return null;

  return (
    <section className="panel standards-panel" aria-label="Flight Rules standards">
      <div className="panel-heading-row">
        <h2>Flight Rules</h2>
        {view.manifest !== undefined && (
          <code className="standards-digest" title={view.manifest.digest}>
            {view.manifest.digest.slice(0, 10)}…
          </code>
        )}
      </div>

      {rows.length > 0 && (
        <div className="standards-counts" aria-label="Standards outcome counts">
          {['passed', 'failed', 'advisory', 'waived', 'not-evaluated', 'not-applicable'].map(
            (status) => (
              <span key={status} className={`standards-disposition disposition-${status}`}>
                {status}: {counts.get(status) ?? 0}
              </span>
            ),
          )}
        </div>
      )}

      <ul className="standards-coverage-list">
        {rows.map((row) => (
          <li key={`${row.id}-r${row.revision}`}>
            <div className="standards-rule-head">
              <code>{visible(row.id)} r{row.revision}</code>
              <strong className={`standards-disposition disposition-${row.disposition}`}>
                {visible(row.disposition)}
              </strong>
            </div>
            <div>{row.statement !== undefined ? visible(row.statement) : null}</div>
            <div className="standards-rule-meta">
              {visible(row.lifecycle)} · {visible(row.level.toUpperCase())} · {visible(row.checker ?? 'no checker')}
            </div>
            {(row.evidence ?? []).map((evidence) => (
              <div className="standards-evidence" key={`${evidence.seq}-${evidence.reference}`}>
                seq {evidence.seq} · {visible(evidence.mechanism)} · {visible(evidence.bearing)} ·{' '}
                <code>{visible(evidence.reference)}</code>
                {evidence.waiver !== undefined && (
                  <span>
                    {' '}— waiver by {visible(evidence.waiver.approver)}, expires {visible(evidence.waiver.expiresAt)}
                  </span>
                )}
              </div>
            ))}
          </li>
        ))}
      </ul>

      {(view.coverage?.drift ?? []).map((drift) => (
        <div className="standards-drift" role="alert" key={drift.seq}>
          <strong>Policy drift refused merge.</strong>
          <div>approved sha256:{visible(drift.approvedDigest)}</div>
          <div>current {drift.currentDigest === undefined ? 'unreadable' : `sha256:${visible(drift.currentDigest)}`}</div>
          <ul>{drift.changedRules.map((change) => <li key={change}>{visible(change)}</li>)}</ul>
          <p>Revise and re-approve the mission against current policy; there is no bypass.</p>
        </div>
      ))}

      {candidates.map((candidate) => (
        <button
          type="button"
          className="standards-waiver-open"
          key={candidate.candidateId}
          disabled={submitting}
          onClick={() => {
            if (selected?.candidateId !== candidate.candidateId) {
              setReason('');
              setExpires(defaultExpiry());
            }
            setSelected(candidate);
            setRecorded(null);
            setError(null);
          }}
        >
          Review exact waiver for {visible(candidate.rule.id)} r{candidate.rule.revision}
        </button>
      ))}

      {selected !== null && (
        <div className="standards-waiver-form">
          <strong>Approve exact human waiver</strong>
          {hasAmbiguous(selected) && (
            <p role="status" className="plan-review-hidden-chars">
              This waiver contains hidden or control characters. Each is shown below as a{' '}
              <code>\uXXXX</code> escape where it occurs; check those places before approving.
            </p>
          )}
          <p><code>{visible(selected.rule.id)} r{selected.rule.revision}</code> — {visible(selected.rule.statement)}</p>
          <p className="standards-evidence">Subject: <code>{visible(selected.findingSubject)}</code></p>
          <p className="standards-evidence">Evidence: {visible(selected.findingEvidence)}</p>
          {sizeNote(selected.findingEvidence) !== null && <div className="dim">{sizeNote(selected.findingEvidence)}</div>}
          <p className="standards-evidence">Run {visible(selected.runId)} · diff sha256:{visible(selected.diffDigest)}</p>
          <details>
            <summary>Affected paths ({selected.affectedPaths.length})</summary>
            <pre>{selected.affectedPaths.map(visiblePath).join('\n')}</pre>
          </details>
          <label>
            Reason
            <textarea value={reason} onChange={(event) => setReason(event.target.value)} />
          </label>
          <label>
            Expires
            <input
              type="datetime-local"
              value={expires}
              onChange={(event) => setExpires(event.target.value)}
            />
          </label>
          <button type="button" disabled={submitting} onClick={() => void approveWaiver()}>
            {submitting ? 'Recording…' : 'Approve this exact exception'}
          </button>
          <button type="button" className="link-btn" onClick={() => setSelected(null)}>
            cancel
          </button>
        </div>
      )}
      {recorded !== null && <p className="standards-recorded">{visible(recorded)}</p>}
      {error !== null && <div className="composer-error" role="alert">{visible(error)}</div>}
    </section>
  );
}
