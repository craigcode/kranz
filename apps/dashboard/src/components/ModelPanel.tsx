// Right column: per-role backend + model + reasoning-effort from state.config.
// Clicking a row opens a small inline editor that POSTs a config-change
// control command (applies to the NEXT spawn — the engine emits config.changed).

import { useId, useState } from 'react';
import { useKranzStore } from '../lib/store';
import {
  BACKEND_OPTIONS,
  EFFORT_OPTIONS,
  MODEL_PLACEHOLDERS,
  effortLevel,
} from '../lib/format';
import { visible } from '../lib/presentation';
import type { AgentBackend, RoleConfig } from '../lib/types';

type ConfigRoleKey = 'orchestrator' | 'worker' | 'validatorScrutiny' | 'validatorFunctional';

interface RoleSelectionPatch {
  backend?: AgentBackend;
  model?: string;
  effort?: string;
}

const ROLE_ROWS: { key: ConfigRoleKey; label: string }[] = [
  { key: 'orchestrator', label: 'Orchestrator' },
  { key: 'worker', label: 'Worker' },
  { key: 'validatorScrutiny', label: 'Scrutiny' },
  { key: 'validatorFunctional', label: 'Functional' },
];

function EffortPips({ effort }: { effort: string }) {
  const level = effortLevel(effort);
  return (
    <span className="pips" title={`effort: ${visible(effort)}`}>
      {[1, 2, 3, 4, 5].map((i) => (
        <span key={i} className={`pip${i <= level ? ' pip-on' : ''}`} aria-hidden="true" />
      ))}
    </span>
  );
}

function RoleEditor(props: {
  roleKey: ConfigRoleKey;
  label: string;
  config: RoleConfig;
  applying: boolean;
  onApply: (selection: RoleSelectionPatch) => void;
  onCancel: () => void;
}) {
  // Untouched fields follow incoming config changes. Only explicit edits
  // belong in the patch. Operator consent cannot travel through this inbox.
  const [changes, setChanges] = useState<RoleSelectionPatch>({});
  const backend = changes.backend ?? props.config.backend ?? 'claude';
  const localModel = backend === 'local' ? props.config.localModel : undefined;
  const modelLabel = localModel ? 'fallback model' : 'model';
  const modelHelpId = useId();
  const model = changes.model ?? props.config.model;
  const effort = changes.effort ?? props.config.reasoningEffort;
  const capped = props.config.maxTurns != null || props.config.maxBudgetUsd != null;
  const currentBackend = props.config.backend ?? 'claude';
  const hasChanges = Object.keys(changes).length > 0;
  return (
    <div className="role-editor">
      <label className="role-editor-field">
        backend
        <select
          value={backend}
          disabled={props.roleKey === 'orchestrator'}
          onChange={(e) => {
            const next = { ...changes };
            if (e.target.value === currentBackend) delete next.backend;
            else next.backend = e.target.value as AgentBackend;
            setChanges(next);
          }}
          aria-label={`${props.label} backend`}
        >
          {/* A backend only operator configuration can select stays visible
              as the current choice instead of reading as claude. */}
          {!(BACKEND_OPTIONS as string[]).includes(currentBackend) && (
            <option value={currentBackend}>{visible(currentBackend)}</option>
          )}
          {BACKEND_OPTIONS.map((option) => (
            <option
              key={option}
              value={option}
              disabled={capped && option !== 'claude' && option !== currentBackend}
            >
              {option}
            </option>
          ))}
        </select>
      </label>
      <label className="role-editor-field">
        {modelLabel}
        <input
          type="text"
          className="mono"
          value={model}
          placeholder={
            (BACKEND_OPTIONS as string[]).includes(backend)
              ? MODEL_PLACEHOLDERS[backend as AgentBackend]
              : undefined
          }
          onChange={(e) => {
            setChanges({ ...changes, model: e.target.value });
          }}
          aria-label={`${props.label} ${modelLabel}`}
          aria-describedby={localModel ? modelHelpId : undefined}
        />
      </label>
      <label className="role-editor-field">
        effort
        <select
          value={effort}
          onChange={(e) => {
            setChanges({ ...changes, effort: e.target.value });
          }}
          aria-label={`${props.label} reasoning effort`}
        >
          {EFFORT_OPTIONS.map((opt) => (
            <option key={opt} value={opt}>
              {opt}
            </option>
          ))}
        </select>
      </label>
      {capped && (
        <div className="role-editor-note dim">
          Only Claude enforces session turn and spending limits. Configure another backend
          without these limits before starting a new mission.
        </div>
      )}
      {(props.roleKey === 'orchestrator' || props.roleKey === 'worker') && (
        <div className="role-editor-note dim">
          {props.roleKey === 'worker' ? 'The worker model floor' : 'The orchestrator backend'} is
          controlled by operator configuration.
        </div>
      )}
      {localModel ? (
        <div className="role-editor-note" id={modelHelpId}>
          Local runs use <bdi className="mono">{visible(localModel)}</bdi>.{' '}
          {props.roleKey === 'worker'
            ? 'The Claude fallback applies on escalation.'
            : 'The fallback applies when you switch backends.'}
        </div>
      ) : (
        <div className="role-editor-note dim">applies to next spawn</div>
      )}
      <div className="role-editor-actions">
        <button type="button" className="btn-small" onClick={props.onCancel}>
          Cancel
        </button>
        <button
          type="button"
          className="btn-small btn-primary"
          disabled={!hasChanges || (changes.model !== undefined && model.trim() === '') || props.applying}
          onClick={() =>
            props.onApply({
              ...changes,
              ...(changes.model !== undefined ? { model: model.trim() } : {}),
            })
          }
        >
          {props.applying ? 'Applying…' : 'Apply'}
        </button>
      </div>
    </div>
  );
}

export function ModelPanel() {
  const missionId = useKranzStore((s) => s.missionId);
  return <MissionModels key={missionId} missionId={missionId} />;
}

function MissionModels({ missionId }: { missionId: string | null }) {
  const config = useKranzStore((s) => s.state?.config ?? null);
  const sendControl = useKranzStore((s) => s.sendControl);
  const [editing, setEditing] = useState<ConfigRoleKey | null>(null);
  const [applying, setApplying] = useState<ConfigRoleKey | null>(null);
  const [notice, setNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);

  if (!config) {
    return (
      <section className="panel">
        <div className="section-label">Models</div>
        <div className="dim panel-empty">—</div>
      </section>
    );
  }

  const apply = async (
    key: ConfigRoleKey,
    selection: RoleSelectionPatch,
  ) => {
    setApplying(key);
    setNotice(null);
    const missionAtSubmit = missionId;
    const rolePatch: Record<string, unknown> = {};
    if (selection.backend !== undefined) rolePatch.backend = selection.backend;
    if (selection.model !== undefined) rolePatch.model = selection.model;
    if (selection.effort !== undefined) rolePatch.reasoningEffort = selection.effort;
    const patch: Record<string, unknown> = {};
    if (Object.keys(rolePatch).length > 0) patch[key] = rolePatch;
    try {
      await sendControl({ kind: 'config-change', patch });
      if (useKranzStore.getState().missionId !== missionAtSubmit) return;
      const fallbackChanged =
        selection.model !== undefined &&
        (selection.backend ?? config[key].backend) === 'local' &&
        config[key].localModel !== undefined;
      setNotice({
        kind: 'ok',
        text: fallbackChanged
          ? 'Fallback change queued. The local model stays the same.'
          : 'queued — applies to next spawn',
      });
      setEditing(null);
    } catch (err) {
      if (useKranzStore.getState().missionId !== missionAtSubmit) return;
      setNotice({
        kind: 'error',
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (useKranzStore.getState().missionId === missionAtSubmit) setApplying(null);
    }
  };

  return (
    <section className="panel model-panel">
      <div className="section-label">Models</div>
      <ul className="model-list">
        {ROLE_ROWS.map(({ key, label }) => {
          const rc = config[key];
          const model = rc.backend === 'local' ? rc.localModel ?? rc.model : rc.model;
          return (
            <li key={key}>
              <button
                type="button"
                className={rc.backend === 'local' ? 'model-row model-row-local' : 'model-row'}
                onClick={() => setEditing(editing === key ? null : key)}
                aria-expanded={editing === key}
                title={`Edit ${label} settings`}
              >
                <span className="model-role">{label}</span>
                <span className="model-backend mono">{visible(rc.backend ?? 'claude')}</span>
                <span className="model-name mono" title={visible(model)}>{visible(model)}</span>
                <EffortPips effort={rc.reasoningEffort} />
              </button>
              {editing === key && (
                <RoleEditor
                  key={`${missionId ?? 'none'}:${key}`}
                  label={label}
                  roleKey={key}
                  config={rc}
                  applying={applying === key}
                  onApply={(selection) => void apply(key, selection)}
                  onCancel={() => setEditing(null)}
                />
              )}
            </li>
          );
        })}
      </ul>
      {notice !== null && (
        <div
          className={`panel-notice${notice.kind === 'error' ? ' panel-error' : ' dim'}`}
          role={notice.kind === 'error' ? 'alert' : 'status'}
        >
          {visible(notice.text)}
        </div>
      )}
    </section>
  );
}
