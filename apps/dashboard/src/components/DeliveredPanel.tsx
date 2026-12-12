// Delivered-stage affordance (roadmap M6 "Merge on both human surfaces"):
// self-contained — keyed off backing state (MissionSummary.merged), not a
// new pipeline model. Renders only for a Complete, not-yet-merged mission:
// the report + diff-stat inline, an UNMERGED badge, the gated Merge button,
// and optional PR handoff (copyable push / gh create — never auto-push).

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { api, ApiError } from '../lib/api';
import { renderMarkdown } from '../lib/markdown';
import { visible } from '../lib/presentation';
import type { PrHandoff } from '../lib/types';

interface Props {
  missionId: string;
  status: string;
  onMerged?: () => void;
}

const SAFE_PR_URL_RE = /^https?:\/\//i;
/** The digest a `base_policy_changed` merge refusal asks to have echoed. */
const BASE_POLICY_DIGEST_RE = /acceptBasePolicy "([0-9a-f]{64})"/;

export function DeliveredPanel(props: Props) {
  if (props.status !== 'complete') return null;
  return <CompletedMission key={props.missionId} {...props} />;
}

function CompletedMission({ missionId, onMerged }: Props) {
  const [merged, setMerged] = useState<boolean | null>(null);
  const [reportMarkdown, setReportMarkdown] = useState<string | null>(null);
  const [diffStat, setDiffStat] = useState<string | null>(null);
  const [prHandoff, setPrHandoff] = useState<PrHandoff | null>(null);
  const [merging, setMerging] = useState(false);
  const [creatingPr, setCreatingPr] = useState(false);
  const [prUrl, setPrUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Set when the last merge was refused because the base branch's gate suite
  // or secret allowlist changed since approval: the digest to accept.
  const [changedPolicy, setChangedPolicy] = useState<string | null>(null);
  const mounted = useRef(false);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    let cancelled = false;
    void api
      .missions()
      .then((missions) => {
        if (cancelled) return;
        const row = missions.find((m) => m.id === missionId);
        setMerged(row?.merged ?? null);
      })
      .catch(() => {
        /* mission list probe failed; avoid unhandled rejection */
      });
    void api
      .reportMd(missionId)
      .then((r) => !cancelled && setReportMarkdown(r.markdown))
      .catch(() => {
        /* report not available yet; panel still shows the diff + merge */
      });
    void api
      .diffStat(missionId)
      .then((r) => !cancelled && setDiffStat(r.diffStat))
      .catch(() => {
        /* diff-stat not available yet */
      });
    void api
      .prHandoff(missionId)
      .then((h) => !cancelled && setPrHandoff(h))
      .catch(() => {
        /* handoff probe failed; merge still available */
      });
    return () => {
      cancelled = true;
    };
  }, [missionId]);

  const onMerge = useCallback((acceptBasePolicy?: string) => {
    setError(null);
    setChangedPolicy(null);
    setMerging(true);
    (acceptBasePolicy === undefined
      ? api.merge(missionId)
      : api.merge(missionId, acceptBasePolicy)
    )
      .then(() => {
        if (!mounted.current) return;
        setMerged(true);
        onMerged?.();
      })
      .catch((err: unknown) => {
        if (!mounted.current) return;
        setError(err instanceof ApiError ? err.message : String(err));
        if (err instanceof ApiError && err.code === 'base_policy_changed') {
          setChangedPolicy(BASE_POLICY_DIGEST_RE.exec(err.message)?.[1] ?? null);
        }
      })
      .finally(() => {
        if (mounted.current) setMerging(false);
      });
  }, [missionId, onMerged]);

  const onCreatePr = useCallback(() => {
    setError(null);
    setCreatingPr(true);
    api
      .createPr(missionId)
      .then((r) => {
        if (!mounted.current) return;
        setPrUrl(r.url);
      })
      .catch((err: unknown) => {
        if (!mounted.current) return;
        setError(err instanceof ApiError ? err.message : String(err));
      })
      .finally(() => {
        if (mounted.current) setCreatingPr(false);
      });
  }, [missionId]);

  const copyCommand = useCallback(async (command: string) => {
    try {
      await navigator.clipboard.writeText(command);
    } catch {
      /* clipboard may be unavailable; command remains selectable in the pre */
    }
  }, []);

  if (merged !== false) return null;

  return (
    <div className="delivered-panel">
      <div className="delivered-header">
        <span className="status-pill pill-unmerged">UNMERGED</span>
        <button type="button" className="btn-small delivered-merge-btn" disabled={merging} onClick={() => onMerge()}>
          {merging ? 'Merging…' : 'Merge'}
        </button>
      </div>
      {diffStat !== null && (
        <pre className="delivered-diff-stat">{visible(diffStat)}</pre>
      )}
      {prHandoff !== null && (
        <div className="delivered-pr-handoff">
          {prHandoff.kind === 'needsPush' && (
            <>
              <p className="delivered-pr-label">
                Branch is local only — kranz never pushes. Copy this for your machine:
              </p>
              <pre className="delivered-pr-command">{visible(prHandoff.command)}</pre>
              <button
                type="button"
                className="btn-small"
                onClick={() => void copyCommand(prHandoff.command)}
              >
                Copy push command
              </button>
            </>
          )}
          {prHandoff.kind === 'readyToCreate' && (
            <>
              <p className="delivered-pr-label">Remote branch present — open a PR (no push):</p>
              <pre className="delivered-pr-command">{visible(prHandoff.command)}</pre>
              <button
                type="button"
                className="btn-small"
                disabled={creatingPr}
                onClick={onCreatePr}
              >
                {creatingPr ? 'Creating PR…' : 'Create PR'}
              </button>
              {prUrl !== null && (
                <p className="delivered-pr-url">
                  {SAFE_PR_URL_RE.test(prUrl) ? (
                    <a href={prUrl} target="_blank" rel="noreferrer">
                      {visible(prUrl)}
                    </a>
                  ) : (
                    <span>{visible(prUrl)}</span>
                  )}
                </p>
              )}
            </>
          )}
          {prHandoff.kind === 'unavailable' && (
            <p className="delivered-pr-unavailable">PR handoff unavailable: {visible(prHandoff.reason)}</p>
          )}
        </div>
      )}
      {reportMarkdown !== null && <div className="delivered-report">{renderMarkdown(visible(reportMarkdown.replace(/\r\n/g, '\n')))}</div>}
      {error !== null && (
        <pre className="picker-error" role="alert">
          {visible(error)}
        </pre>
      )}
      {changedPolicy !== null && (
        <button
          type="button"
          className="btn-small"
          disabled={merging}
          onClick={() => onMerge(changedPolicy)}
        >
          Accept base policy change and merge
        </button>
      )}
    </div>
  );
}
