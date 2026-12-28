import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { act, render, screen, cleanup, fireEvent, waitFor } from '@testing-library/react';
import { RunQueueButton } from './RunQueueButton';
import { useKranzStore } from '../lib/store';
import type { DrainState, QueueEntry, QueueState } from '../lib/types';

vi.mock('../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../lib/api')>('../lib/api');
  return {
    ...actual,
    api: {
      queue: vi.fn(),
      drainQueue: vi.fn(),
    },
  };
});

import { api, ApiError } from '../lib/api';

const INITIAL_STORE_STATE = useKranzStore.getState();

function makeEntry(overrides: Partial<QueueEntry> = {}): QueueEntry {
  return { missionId: 'm-1', priority: 5, seq: 1, ...overrides };
}

function idleDrain(): DrainState {
  return { live: false, currentMissionId: null, ran: [] };
}

function makeQueue(overrides: Partial<QueueState> = {}): QueueState {
  return { entries: [], busyWith: null, drain: idleDrain(), ...overrides };
}

beforeEach(() => {
  cleanup();
  window.location.hash = '';
  useKranzStore.setState({ ...INITIAL_STORE_STATE }, true);
  vi.mocked(api.queue).mockReset();
  vi.mocked(api.drainQueue).mockReset();
});

afterEach(() => {
  window.location.hash = '';
  useKranzStore.setState({ ...INITIAL_STORE_STATE }, true);
  vi.useRealTimers();
});

describe('RunQueueButton', () => {
  it('disables the button and shows "queue empty" when there are no entries', async () => {
    vi.mocked(api.queue).mockResolvedValueOnce(makeQueue({ entries: [] }));

    render(<RunQueueButton />);

    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(true));
    expect(screen.getByText('queue empty')).toBeTruthy();
  });

  it('enables the button and shows the queued count when entries exist', async () => {
    vi.mocked(api.queue).mockResolvedValueOnce(
      makeQueue({ entries: [makeEntry({ missionId: 'm-1' }), makeEntry({ missionId: 'm-2', seq: 2 })] }),
    );

    render(<RunQueueButton />);

    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));
    expect(screen.getByText('2 queued')).toBeTruthy();
  });

  it('calls api.drainQueue on click and renders the live draining state', async () => {
    vi.mocked(api.queue).mockResolvedValueOnce(makeQueue({ entries: [makeEntry()] }));
    vi.mocked(api.drainQueue).mockResolvedValueOnce({
      live: true,
      currentMissionId: 'm-1',
      ran: [],
    });

    render(<RunQueueButton />);

    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));

    fireEvent.click(button);

    expect(api.drainQueue).toHaveBeenCalledTimes(1);
    expect(await screen.findByText('Draining… m-1')).toBeTruthy();
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(true));
  });

  it('shows a passive "token required" status when the poll 401s (no error banner)', async () => {
    vi.mocked(api.queue).mockRejectedValueOnce(new ApiError(401, 'missing or invalid token'));

    render(<RunQueueButton />);

    expect(await screen.findByText('token required')).toBeTruthy();
    // Passive state only: no alert banner, and the poll went through the
    // fail-fast path so the TokenPrompt gate is never touched.
    expect(screen.queryByRole('alert')).toBeNull();
    expect(api.queue).toHaveBeenCalledWith({
      tokenGate: false,
      repoId: null,
      signal: expect.any(AbortSignal),
    });
  });

  it('surfaces a failed drain POST as an inline error', async () => {
    vi.mocked(api.queue).mockResolvedValueOnce(makeQueue({ entries: [makeEntry()] }));
    vi.mocked(api.drainQueue).mockRejectedValueOnce(new ApiError(401, 'missing token'));

    render(<RunQueueButton />);

    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));

    fireEvent.click(button);

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe('missing token');
  });

  it('disables the button while the drain POST is in flight (double-click guard)', async () => {
    vi.mocked(api.queue).mockResolvedValueOnce(makeQueue({ entries: [makeEntry()] }));
    let resolveDrain!: (v: DrainState) => void;
    vi.mocked(api.drainQueue).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveDrain = resolve;
        }),
    );

    render(<RunQueueButton />);

    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));

    fireEvent.click(button);
    expect(button.hasAttribute('disabled')).toBe(true);

    fireEvent.click(button);
    expect(api.drainQueue).toHaveBeenCalledTimes(1);

    resolveDrain({ live: true, currentMissionId: 'm-1', ran: [] });
    expect(await screen.findByText('Draining… m-1')).toBeTruthy();
  });

  it('pins drainQueue and its follow-up queue call to the originating repoId and aborts on repo switch or unmount', async () => {
    window.location.hash = '#/r/alpha';
    useKranzStore.setState({ repoId: 'alpha' });
    vi.mocked(api.queue)
      .mockResolvedValueOnce(makeQueue({ entries: [makeEntry({ missionId: 'm-alpha' })] }))
      .mockResolvedValueOnce(
        makeQueue({
          entries: [makeEntry({ missionId: 'm-alpha' })],
          drain: { live: true, currentMissionId: 'm-alpha', ran: [] },
        }),
      );
    vi.mocked(api.drainQueue).mockResolvedValueOnce({
      live: true,
      currentMissionId: 'm-alpha',
      ran: [],
    });

    const { rerender, unmount } = render(<RunQueueButton />);
    const button = (await screen.findByRole('button', { name: 'Run queue' })) as HTMLButtonElement;
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));

    fireEvent.click(button);

    await screen.findByText('Draining… m-alpha');
    expect(api.drainQueue).toHaveBeenCalledWith({
      repoId: 'alpha',
      signal: expect.any(AbortSignal),
    });
    expect(api.queue).toHaveBeenNthCalledWith(2, {
      repoId: 'alpha',
      signal: expect.any(AbortSignal),
    });

    // Now start a second drain on beta, then switch to gamma while in flight:
    // the in-flight signal must abort and a late failure must not appear on gamma.
    window.location.hash = '#/r/beta';
    vi.mocked(api.queue)
      .mockResolvedValueOnce(makeQueue({ entries: [makeEntry({ missionId: 'm-beta' })] }))
      .mockResolvedValueOnce(makeQueue({ entries: [makeEntry({ missionId: 'm-gamma' })] }));
    act(() => {
      useKranzStore.setState({ repoId: 'beta' });
    });
    rerender(<RunQueueButton />);
    const betaButton = screen.getByRole('button', { name: 'Run queue' }) as HTMLButtonElement;
    await waitFor(() => expect(betaButton.hasAttribute('disabled')).toBe(false));

    let rejectBetaDrain!: (err: Error) => void;
    vi.mocked(api.drainQueue).mockImplementationOnce(
      () => new Promise((_, reject) => { rejectBetaDrain = reject; }),
    );
    fireEvent.click(betaButton);
    const betaScope = vi.mocked(api.drainQueue).mock.calls[1][0];
    expect(betaScope?.repoId).toBe('beta');
    expect(betaScope?.signal?.aborted).toBe(false);

    window.location.hash = '#/r/gamma';
    act(() => {
      useKranzStore.setState({ repoId: 'gamma' });
    });
    rerender(<RunQueueButton />);
    expect(betaScope?.signal?.aborted).toBe(true);

    await act(async () => {
      rejectBetaDrain(new ApiError(500, 'late beta error'));
    });
    expect(screen.queryByRole('alert')).toBeNull();
    const gammaButton = screen.getByRole('button', { name: 'Run queue' }) as HTMLButtonElement;
    await waitFor(() => expect(gammaButton.hasAttribute('disabled')).toBe(false));

    // Unmounting while a drain is in flight aborts its signal too.
    vi.mocked(api.drainQueue).mockImplementationOnce(() => new Promise(() => {}));
    fireEvent.click(gammaButton);
    const gammaScope = vi.mocked(api.drainQueue).mock.calls[2][0];
    expect(gammaScope?.signal?.aborted).toBe(false);
    unmount();
    expect(gammaScope?.signal?.aborted).toBe(true);
  });
});
