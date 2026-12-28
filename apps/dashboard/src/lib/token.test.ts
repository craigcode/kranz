import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import {
  awaitToken,
  cancelTokenPrompt,
  clearToken,
  provideToken,
  resolveToken,
  setToken,
  tokenGateSnapshot,
} from './token';

const STORAGE_KEY = 'kranz-token';

beforeEach(() => {
  clearToken();
  sessionStorage.removeItem(STORAGE_KEY);
  delete window.__KRANZ_TOKEN__;
  cancelTokenPrompt();
});

afterEach(() => {
  cancelTokenPrompt();
  clearToken();
  sessionStorage.removeItem(STORAGE_KEY);
});

describe('clearToken', () => {
  it('removes the cached and sessionStorage token so resolveToken returns null', () => {
    setToken('stale-after-restart');
    expect(resolveToken()).toBe('stale-after-restart');
    expect(sessionStorage.getItem(STORAGE_KEY)).toBe('stale-after-restart');

    clearToken();

    expect(sessionStorage.getItem(STORAGE_KEY)).toBeNull();
    expect(resolveToken()).toBeNull();
  });
});

describe('awaitToken on 401 rejection', () => {
  it('removes obsolete requests without cancelling other waiters', async () => {
    const first = new AbortController();
    const second = new AbortController();
    const a = awaitToken(first.signal);
    const b = awaitToken(second.signal);
    first.abort();
    await expect(a).rejects.toMatchObject({ name: 'AbortError' });
    expect(tokenGateSnapshot().needed).toBe(true);
    second.abort();
    await expect(b).rejects.toMatchObject({ name: 'AbortError' });
    expect(tokenGateSnapshot().needed).toBe(false);
  });

  it('clears a stale sessionStorage token so the next paste is required', async () => {
    setToken('stale-after-restart');
    expect(sessionStorage.getItem(STORAGE_KEY)).toBe('stale-after-restart');

    const pending = awaitToken();
    expect(tokenGateSnapshot()).toEqual({ needed: true, rejected: true });
    expect(sessionStorage.getItem(STORAGE_KEY)).toBeNull();
    expect(resolveToken()).toBeNull();

    provideToken('fresh-token');
    await pending;
    expect(resolveToken()).toBe('fresh-token');
  });

  it('keeps rejected:true when a second 401 arrives after the first cleared the token', async () => {
    setToken('stale-after-restart');

    // First 401: had a token, so the gate escalates to rejected and clears it.
    const first = awaitToken();
    expect(tokenGateSnapshot()).toEqual({ needed: true, rejected: true });
    expect(resolveToken()).toBeNull();

    // Second concurrent 401 arrives with no stored token left — it must not
    // downgrade the prompt back to the generic wording.
    const second = awaitToken();
    expect(tokenGateSnapshot()).toEqual({ needed: true, rejected: true });

    // Gate resolution resets the escalation for the next round.
    provideToken('fresh-token');
    await Promise.all([first, second]);
    expect(tokenGateSnapshot()).toEqual({ needed: false, rejected: false });
  });

  it('does not wipe a freshly pasted token when a stale concurrent 401 arrives late', async () => {
    setToken('T1');

    // Request A and B both sent T1. A gets 401 first and triggers the prompt.
    const reqA = awaitToken(undefined, 'T1');
    expect(tokenGateSnapshot()).toEqual({ needed: true, rejected: true });
    expect(resolveToken()).toBeNull();

    // User pastes fresh token T2; Request A unblocks.
    provideToken('T2');
    await reqA;
    expect(resolveToken()).toBe('T2');
    expect(tokenGateSnapshot()).toEqual({ needed: false, rejected: false });

    // Request B's stale 401 (which had sent T1) arrives after T2 is active.
    // It must resolve immediately for retry without clearing T2 or reopening the prompt.
    await awaitToken(undefined, 'T1');
    expect(resolveToken()).toBe('T2');
    expect(sessionStorage.getItem(STORAGE_KEY)).toBe('T2');
    expect(tokenGateSnapshot()).toEqual({ needed: false, rejected: false });

    // Same when a concurrent request originally sent no token at all.
    await awaitToken(undefined, null);
    expect(resolveToken()).toBe('T2');
    expect(tokenGateSnapshot()).toEqual({ needed: false, rejected: false });

    // A genuine 401 for T2 itself still clears T2 and reopens the prompt.
    const reqC = awaitToken(undefined, 'T2');
    expect(resolveToken()).toBeNull();
    expect(tokenGateSnapshot()).toEqual({ needed: true, rejected: true });
    provideToken('T3');
    await reqC;
    expect(resolveToken()).toBe('T3');
  });
});
