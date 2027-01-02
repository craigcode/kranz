// #/backlog/<slug> — one ticket in full: goal/context (rendered as markdown),
// scoping answers / acceptance hints / needs-context questions as lists, any
// wrong-plan escalation reason, a
// Draft button with live progress from the drafted mission's WS feed
// (draftTicket already calls connectMission — this pane just renders
// s.events/s.state the same way ProgressLog does), and a blocked-by-aware
// Queue button (courtesy mirror only: the server's 409 stays authoritative
// — see docs/tickets.md "Dependencies (blocked-by)").

import { useEffect, useState } from 'react';
import { useKranzStore } from '../lib/store';
import { api } from '../lib/api';
import { renderMarkdown } from '../lib/markdown';
import { relTime } from '../lib/format';
import { repoHash } from '../lib/routes';
import { visible } from '../lib/presentation';
import { isUnconsentedSignal } from '../lib/pipelineRows';
import { ReviewablePlan } from './PipelineView';
import type { MissionEvent, Ticket } from '../lib/types';

function describeEvent(e: MissionEvent): string {
  switch (e.type) {
    case 'worker.message':
      return `${e.payload.runId}: ${e.payload.content}`;
    case 'worker.spawned':
      return `worker ${e.payload.runId} spawned`;
    case 'worker.completed':
      return `worker ${e.payload.runId} completed (${e.payload.result})`;
    case 'mission.completed':
      return 'mission completed';
    case 'mission.failed':
      return `mission failed: ${e.payload.reason}`;
    default:
      return e.type;
  }
}

function ListSection({ title, items }: { title: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <div className="ticket-section">
      <div className="section-label">{title}</div>
      <ul>
        {items.map((item, i) => (
          <li key={i}>{visible(item)}</li>
        ))}
      </ul>
    </div>
  );
}

export function TicketDetail({ slug }: { slug: string }) {
  return <TicketContent key={slug} slug={slug} />;
}

function TicketContent({ slug }: { slug: string }) {
  const [ticket, setTicket] = useState<Ticket | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selectedTracedMission, setSelectedTracedMission] = useState<string>('');

  const loadTickets = useKranzStore((s) => s.loadTickets);
  const ticketError = useKranzStore((s) => s.ticketError);
  const draftTicket = useKranzStore((s) => s.draftTicket);
  const approveTicket = useKranzStore((s) => s.approveTicket);
  const ticketBusySlug = useKranzStore((s) => s.ticketBusySlug);
  const missionId = useKranzStore((s) => s.missionId);
  const draftingSlug = useKranzStore((s) => s.draftingSlug);
  const connection = useKranzStore((s) => s.connection);
  const events = useKranzStore((s) => s.events);
  const missionState = useKranzStore((s) => s.state);

  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let cancelled = false;
    api
      .ticket(slug)
      .then((t) => {
        if (cancelled) return;
        setTicket(t);
        setSelectedTracedMission(t.tracedFromMission ?? '');
      })
      .catch((err: unknown) => {
        if (!cancelled) setLoadError(err instanceof Error ? err.message : String(err));
      });
    void loadTickets();
    return () => { cancelled = true; };
  }, [slug, attempt, loadTickets]);

  const retry = () => {
    setLoadError(null);
    setAttempt((n) => n + 1);
  };

  if (loadError !== null) {
    return (
      <div className="picker-error" role="alert">
        Could not load ticket: {visible(loadError)}{' '}
        <button type="button" className="btn-small" onClick={retry}>
          retry
        </button>
      </div>
    );
  }

  if (ticket === null) {
    return (
      <div className="dim picker-empty" role="status">
        Loading ticket…
      </div>
    );
  }

  const needsConsent = isUnconsentedSignal(ticket);
  const showApprove = ticket.state === 'review' || ticket.state === 'parked';
  const ticketBusy = ticketBusySlug !== null;
  const approveDisabled = ticket.isBlocked || ticketBusy;
  const approveTitle = ticket.isBlocked
    ? `blocked by ${ticket.blockedBy.join(', ')}`
    : 'queue for run';
  // Only show draft progress when the live feed belongs to THIS ticket —
  // matching ticket.missionId, or a mission this ticket's own Draft action
  // just created (draftingSlug: the local ticket record still says
  // missionId:null until it is re-fetched). Hide when the feed is for a
  // different mission so a previously viewed mission cannot leak here.
  const showDraftProgress =
    missionId !== null &&
    (ticket.missionId === missionId || draftingSlug === ticket.slug);

  return (
    <div className="picker">
      <div className="picker-box ticket-detail">
        <div className="picker-title">
          <span className="picker-brand mono">KRANZ</span>
          <span className="mono">{visible(ticket.slug)}</span>
          <span className={`status-pill pill-${ticket.state}`}>
            <span className="status-dot" aria-hidden="true" />
            {ticket.state}
          </span>
          <button
            type="button"
            className="btn-small new-mission-btn"
            onClick={() => {
              window.location.hash = repoHash('backlog');
            }}
          >
            backlog
          </button>
        </div>

        <h2>{visible(ticket.title)}</h2>

        <div className="ticket-section">
          <div className="section-label">Goal</div>
          {renderMarkdown(visible(ticket.goal.replace(/\r\n/g, '\n')))}
        </div>

        <div className="ticket-section">
          <div className="section-label">Context</div>
          {renderMarkdown(visible(ticket.context.replace(/\r\n/g, '\n')))}
        </div>

        <ListSection title="Scoping answers" items={ticket.scopingAnswers} />
        <ListSection title="Acceptance hints" items={ticket.acceptanceHints} />
        {ticket.reviewArtifact != null && (
          <div className="ticket-section">
            <div className="section-label">Review artifact contract</div>
            <div>
              <span className="dim">read-only input </span>
              <code>{visible(ticket.reviewArtifact)}</code>
            </div>
            <div>
              <span className="dim">required output </span>
              <code>{visible(ticket.reviewOutput ?? '')}</code>
            </div>
          </div>
        )}
        {(ticket.signal != null || ticket.signalProposal != null) && (
          <div className="ticket-section" data-testid="signal-proposal-section">
            <div className="section-label">Signal proposal</div>
            {ticket.signal != null && (
              <div>
                <span className="dim">signal </span>
                <code>{visible(ticket.signal)}</code>
              </div>
            )}
            <div>
              <span className="dim">consent </span>
              <code>{needsConsent ? 'unconsented' : 'consented'}</code>
            </div>
            {needsConsent && (
              <p className="dim">
                A monitoring signal raised this ticket and no human has consented to it.
                Consent and draft records your consent, then drafts a plan.
              </p>
            )}
            {ticket.tracedFromMission != null && (
              <div>
                <span className="dim">traced from mission </span>
                <code>{visible(ticket.tracedFromMission)}</code>
              </div>
            )}
            {ticket.signalCandidates != null && ticket.signalCandidates.length > 0 && (
              <div>
                <label>
                  <span className="dim">Confirm traced-from-mission </span>
                  <select
                    aria-label="Confirm traced-from-mission"
                    value={selectedTracedMission}
                    onChange={(e) => setSelectedTracedMission(e.target.value)}
                  >
                    <option value="">None (unconfirmed)</option>
                    {ticket.signalCandidates.map((cand) => (
                      <option key={cand} value={cand}>
                        {visible(cand)}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}
          </div>
        )}
        <ListSection title="Needs context" items={ticket.needsContext} />
        {ticket.wrongPlan !== null && (
          <div className="ticket-section">
            <div className="section-label">Wrong plan (planner escalation)</div>
            <p>{visible(ticket.wrongPlan)}</p>
          </div>
        )}

        {ticketError !== null && (
          <div className="picker-error" role="alert">
            {visible(ticketError)}
          </div>
        )}

        {showApprove && ticket.missionId != null && (
          <div className="ticket-section" data-testid="ticket-plan-under-review">
            <div className="section-label">Plan under review</div>
            <ReviewablePlan key={ticket.missionId} missionId={ticket.missionId} />
          </div>
        )}

        <div className="composer-row">
          <button
            type="button"
            className="btn-small"
            disabled={ticketBusy}
            onClick={() => {
              const traced = selectedTracedMission.trim();
              if (needsConsent || traced !== '') {
                void draftTicket(slug, {
                  consentSignal: needsConsent ? true : undefined,
                  tracedFromMission: traced !== '' ? traced : undefined,
                });
              } else {
                void draftTicket(slug);
              }
            }}
          >
            {needsConsent ? 'Consent and draft' : 'Draft'}
          </button>
          {showApprove && (
            <button
              type="button"
              className="btn-small"
              disabled={approveDisabled}
              title={approveTitle}
              onClick={() => void approveTicket(slug, false, ticket.missionId ?? null)}
            >
              Queue for run
            </button>
          )}
        </div>

        {showDraftProgress && (
          <div className="ticket-section">
            <div className="section-label">Draft progress ({connection})</div>
            {missionState !== null && (
              <div className="dim">mission status: {missionState.mission.status}</div>
            )}
            <ul className="log-list">
              {events.map((e) => (
                <li key={e.seq} className="log-row">
                  <span className="log-text">{visible(describeEvent(e))}</span>
                  <span className="log-time dim mono">{relTime(e.ts)}</span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </div>
  );
}
