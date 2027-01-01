import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { ModelPanel } from './ModelPanel';
import { useKranzStore } from '../lib/store';
import type { MissionConfig, MissionState, RoleConfig } from '../lib/types';

const INITIAL_STORE_STATE = useKranzStore.getState();

function role(model: string): RoleConfig {
  return { model, reasoningEffort: 'medium' };
}

function config(): MissionConfig {
  return {
    orchestrator: role('opus'),
    worker: role('sonnet'),
    validatorScrutiny: role('opus'),
    validatorFunctional: role('sonnet'),
    skipScrutiny: false,
    skipFunctional: false,
    maxFixCyclesPerMilestone: 2,
    maxRespawns: 2,
    maxParallelWorkers: 1,
    eventStreamThrottleMs: 250,
    denyPatterns: [],
    allowValidatorCommands: [],
    dangerouslyAllowAll: false,
    allowBelowDefaultWorkerModel: false,
  };
}

function missionState(): MissionState {
  return {
    mission: {
      id: 'm-1',
      goal: 'test backend UI',
      validationContract: [],
      milestones: [],
      status: 'running',
      createdAt: '2026-07-10T00:00:00Z',
      baseBranch: 'main',
      missionBranch: 'kranz/mission-m-1',
    },
    runs: {},
    totals: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
    totalCostUsd: 0,
    localExecutorMilestones: 0,
    escalatedMilestones: 0,
    pendingUserMessages: [],
    recentDecisions: [],
    config: config(),
    latestPlanRevision: 0,
    lastSeq: 1,
  };
}

beforeEach(() => {
  cleanup();
  useKranzStore.setState(
    {
      ...INITIAL_STORE_STATE,
      missionId: 'm-1',
      state: missionState(),
    },
    true,
  );
});

describe('ModelPanel', () => {
  it('keeps consent-only settings out of control inbox patches', () => {
    render(<ModelPanel />);
    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    expect(screen.queryByRole('checkbox')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Orchestrator/ }));
    expect((screen.getByLabelText('Orchestrator backend') as HTMLSelectElement).disabled).toBe(true);
    expect((screen.getByLabelText('Orchestrator model') as HTMLInputElement).disabled).toBe(false);
  });

  it('keeps session limits when editing a capped role', () => {
    const state = missionState();
    state.config.worker.maxTurns = 50;
    useKranzStore.setState({ state });
    render(<ModelPanel />);
    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    expect((screen.getByRole('option', { name: 'codex' }) as HTMLOptionElement).disabled).toBe(true);
    expect((screen.getByRole('option', { name: 'claude' }) as HTMLOptionElement).disabled).toBe(false);
  });

  it('shows the active local model and edits only the Claude fallback', async () => {
    const state = missionState();
    state.config.worker = { ...role('sonnet'), backend: 'local', localModel: 'org/model:7b' };
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ state, sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker.*local.*org\/model:7b/ }));
    const backend = screen.getByLabelText('Worker backend') as HTMLSelectElement;
    expect(backend.value).toBe('local');
    const fallback = screen.getByLabelText('Worker fallback model') as HTMLInputElement;
    expect(fallback.value).toBe('sonnet');
    expect(screen.queryByDisplayValue('org/model:7b')).toBeNull();
    expect(screen.getByText(/Claude fallback applies on escalation/)).toBeTruthy();
    fireEvent.change(fallback, { target: { value: 'opus' } });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));

    expect((await screen.findByRole('status')).textContent).toContain('Fallback change queued');
    expect(sendControl).toHaveBeenCalledWith({
      kind: 'config-change',
      patch: { worker: { model: 'opus' } },
    });
  });

  it('follows backend changes without leaking the local override into the patch', async () => {
    const state = missionState();
    state.config.worker = { ...role('sonnet'), backend: 'local', localModel: 'org/model:7b' };
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ state, sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    const backend = screen.getByLabelText('Worker backend');
    fireEvent.change(backend, { target: { value: 'claude' } });
    expect(screen.getByLabelText('Worker model')).toBeTruthy();
    fireEvent.change(backend, { target: { value: 'local' } });
    expect(screen.getByLabelText('Worker fallback model')).toBeTruthy();

    const updated = missionState();
    updated.config.worker = { ...state.config.worker, backend: 'claude' };
    useKranzStore.setState({ state: updated });
    expect(await screen.findByRole('button', { name: /Worker.*claude.*sonnet/ })).toBeTruthy();
    expect(screen.queryByText('org/model:7b')).toBeNull();
    fireEvent.change(screen.getByLabelText('Worker model'), { target: { value: 'opus' } });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    expect((await screen.findByRole('status')).textContent).toContain('next spawn');
    expect(sendControl).toHaveBeenCalledWith({
      kind: 'config-change',
      patch: { worker: { model: 'opus' } },
    });
  });

  it('preserves the single-model local editor without an override', () => {
    const state = missionState();
    state.config.worker = { ...role('legacy-model'), backend: 'local' };
    useKranzStore.setState({ state });
    render(<ModelPanel />);
    fireEvent.click(screen.getByRole('button', { name: /Worker.*local.*legacy-model/ }));
    expect((screen.getByLabelText('Worker model') as HTMLInputElement).value).toBe('legacy-model');
  });

  it('queues a backend-aware worker patch', async () => {
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    fireEvent.change(screen.getByLabelText('Worker backend'), { target: { value: 'codex' } });
    fireEvent.change(screen.getByLabelText('Worker model'), {
      target: { value: 'gpt-5-codex' },
    });
    fireEvent.change(screen.getByLabelText('Worker reasoning effort'), {
      target: { value: 'high' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));

    await waitFor(() => {
      expect(sendControl).toHaveBeenCalledWith({
        kind: 'config-change',
        patch: {
          worker: {
            backend: 'codex',
            model: 'gpt-5-codex',
            reasoningEffort: 'high',
          },
        },
      });
    });
    expect((await screen.findByRole('status')).textContent).toContain('queued');
  });

  it('shows a synchronous floor rejection as an alert and leaves the editor open', async () => {
    const sendControl = vi
      .fn()
      .mockRejectedValue(new Error('worker.model is below the default worker tier'));
    useKranzStore.setState({ sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    fireEvent.change(screen.getByLabelText('Worker backend'), { target: { value: 'droid' } });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('below the default worker tier');
    expect(screen.getByLabelText('Worker backend')).toBeTruthy();
  });

  it('does not overwrite backend or model changes received while the editor is open', async () => {
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    const updated = missionState();
    updated.config.worker = {
      backend: 'droid',
      model: 'fable',
      reasoningEffort: 'medium',
    };
    useKranzStore.setState({ state: updated });
    fireEvent.change(screen.getByLabelText('Worker reasoning effort'), {
      target: { value: 'high' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));

    await waitFor(() => {
      expect(sendControl).toHaveBeenCalledWith({
        kind: 'config-change',
        patch: { worker: { reasoningEffort: 'high' } },
      });
    });
  });

  it('clears editor and notice state when the selected mission changes', async () => {
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    fireEvent.change(screen.getByLabelText('Worker backend'), { target: { value: 'codex' } });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    await screen.findByRole('status');

    useKranzStore.setState({ missionId: 'm-2', state: missionState() });
    await waitFor(() => {
      expect(screen.queryByRole('status')).toBeNull();
      expect(screen.queryByLabelText('Worker backend')).toBeNull();
    });
  });

  it('escapes display controls in configured names and server errors', async () => {
    const state = missionState();
    state.config.worker = { ...role('son\u202enet'), backend: 'local', localModel: 'q\u200bwen' };
    const sendControl = vi.fn().mockRejectedValue(new Error('refused\u202e: txet'));
    useKranzStore.setState({ state, sendControl });
    render(<ModelPanel />);

    const row = screen.getByRole('button', { name: /Worker/ });
    expect(row.textContent).toContain('q\\u200bwen');
    expect(row.textContent).not.toContain('\u200b');
    fireEvent.click(row);
    expect(screen.getByText(/Local runs use/).textContent).toContain('q\\u200bwen');
    fireEvent.change(screen.getByLabelText('Worker reasoning effort'), {
      target: { value: 'high' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('refused\\u202e: txet');
  });

  it('shows a backend outside the selectable list as the current choice', () => {
    for (const backend of ['acp', 'cursor'] as const) {
      const state = missionState();
      state.config.worker = { ...role('agent-model'), backend };
      useKranzStore.setState({ state });
      render(<ModelPanel />);
      fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
      const select = screen.getByLabelText('Worker backend') as HTMLSelectElement;
      expect(select.value).toBe(backend);
      cleanup();
    }
  });

  it('lists kimi as a selectable worker backend', async () => {
    const sendControl = vi.fn().mockResolvedValue(undefined);
    useKranzStore.setState({ sendControl });
    render(<ModelPanel />);

    fireEvent.click(screen.getByRole('button', { name: /Worker/ }));
    const backendSelect = screen.getByLabelText('Worker backend') as HTMLSelectElement;
    const optionValues = Array.from(backendSelect.options).map((option) => option.value);
    expect(optionValues).toContain('kimi');

    fireEvent.change(backendSelect, { target: { value: 'kimi' } });
    expect(backendSelect.value).toBe('kimi');
  });
});
