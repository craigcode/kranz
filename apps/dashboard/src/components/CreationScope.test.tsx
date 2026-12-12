import { afterEach, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useKranzStore } from '../lib/store';
import { cancelTokenPrompt, clearToken, provideToken, tokenGateSnapshot } from '../lib/token';
import { NewMission } from './NewMission';
import { NewTicket } from './NewTicket';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  cancelTokenPrompt();
  clearToken();
  window.history.replaceState(null, '', '#/');
  useKranzStore.setState({ repoId: null });
});

function submit(kind: 'mission' | 'ticket') {
  window.history.replaceState(null, '', kind === 'ticket' ? '#/r/alpha/new-ticket' : '#/r/alpha/new');
  useKranzStore.setState({ repoId: 'alpha' });
  const form = render(kind === 'ticket' ? <NewTicket /> : <NewMission />);
  if (kind === 'ticket') {
    fireEvent.change(screen.getByLabelText('Slug'), { target: { value: 'shared' } });
    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'Shared' } });
  }
  fireEvent.change(screen.getByLabelText('Goal'), { target: { value: 'Fix it' } });
  fireEvent.click(screen.getByRole('button', { name: `Create ${kind}` }));
  return form;
}

it.each(['mission', 'ticket'] as const)('a late %s creation cannot navigate into another repo', async (kind) => {
  let release!: (value: Response) => void;
  // Even if the server accepted the request and ignores cancellation, the old
  // response has no authority over another project's selection.
  const pending = new Promise<Response>((resolve) => { release = resolve; });
  const fetch = vi.spyOn(globalThis, 'fetch').mockReturnValue(pending);
  submit(kind);
  expect(fetch.mock.calls[0][0]).toContain(`/api/repos/alpha/${kind}s`);
  window.history.replaceState(null, '', '#/r/beta/board');
  window.dispatchEvent(new HashChangeEvent('hashchange'));
  expect(fetch.mock.calls[0][1]?.signal?.aborted).toBe(true);
  await act(async () => {
    release(new Response(JSON.stringify({ id: 'm-same', slug: 'shared' }), {
      headers: { 'content-type': 'application/json' },
    }));
    await pending;
  });
  expect(window.location.hash).toBe('#/r/beta/board');
});

it.each(['mission', 'ticket'] as const)('leaving %s creation cancels its 401 wait and retry', async (kind) => {
  const fetch = vi.spyOn(globalThis, 'fetch').mockResolvedValueOnce(new Response(null, { status: 401 }));
  const form = submit(kind);
  await waitFor(() => expect(tokenGateSnapshot().needed).toBe(true));
  form.unmount();
  expect(tokenGateSnapshot().needed).toBe(false);
  await act(async () => { provideToken('fresh'); });
  expect(fetch).toHaveBeenCalledTimes(1);
});
