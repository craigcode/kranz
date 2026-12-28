import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { StandardsPanel } from './StandardsPanel';
import { useKranzStore } from '../lib/store';
import type { MissionStandardsView, MissionState } from '../lib/types';

vi.mock('../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../lib/api')>('../lib/api');
  return {
    ...actual,
    api: {
      standards: vi.fn(),
      approveStandardsWaiver: vi.fn(),
    },
  };
});

import { api, ApiError } from '../lib/api';

const INITIAL_STORE_STATE = useKranzStore.getState();

function view(): MissionStandardsView {
  const rule = {
    id: 'ENG-SEC-007',
    revision: 2,
    rfc: 'RFC-007',
    level: 'must',
    effectiveStatus: 'enforced',
    statement: 'Authentication changes require negative-path proof.',
    domains: ['security'],
    stages: ['validation'],
    whenPaths: ['src/auth/'],
    taskClasses: [],
    checker: 'gate:auth-negative',
    waivable: true,
  };
  return {
    manifest: {
      packName: 'engineering-codex',
      packDir: 'vendor/codex',
      standardsRoot: 'standards',
      digest: 'ab'.repeat(32),
      source: 'repo-tracked',
      rules: [rule],
    },
    coverage: {
      packName: 'engineering-codex',
      packDir: 'vendor/codex',
      standardsRoot: 'standards',
      digest: 'ab'.repeat(32),
      source: 'repo-tracked',
      approvalSeq: 2,
      rules: [
        {
          id: rule.id,
          revision: rule.revision,
          lifecycle: 'enforced',
          level: 'must',
          checker: rule.checker,
          statement: rule.statement,
          disposition: 'failed',
          evidence: [
            {
              seq: 9,
              event: 'validation.finding',
              mechanism: '__engine__',
              bearing: 'fail',
              reference: `flight-rule:${rule.id}`,
            },
          ],
        },
      ],
      drift: [
        {
          seq: 12,
          approvedDigest: 'ab'.repeat(32),
          currentDigest: 'cd'.repeat(32),
          changedRules: ['ENG-SEC-007 checker changed'],
        },
      ],
    },
    waiverCandidates: [
      {
        rule,
        candidateId: 'ef'.repeat(32),
        affectedPaths: ['src/auth/login.ts'],
        diffDigest: 'de'.repeat(32),
        findingSubject: `flight-rule:${rule.id}`,
        findingEvidence: 'negative-path test failed at assertion 4',
        runId: '__engine__',
      },
    ],
  };
}

beforeEach(() => {
  cleanup();
  useKranzStore.setState({ ...INITIAL_STORE_STATE, missionId: 'm-1' }, true);
  vi.mocked(api.standards).mockReset();
  vi.mocked(api.approveStandardsWaiver).mockReset();
  vi.mocked(api.standards).mockResolvedValue(view());
});

describe('StandardsPanel', () => {
  it('flight_rules_dashboard_renders_text_status_drift_and_exact_waiver_evidence', async () => {
    render(<StandardsPanel />);

    expect(await screen.findByText('failed: 1')).toBeTruthy();
    expect(screen.getByText('ENG-SEC-007 r2')).toBeTruthy();
    expect(screen.getByText('Policy drift refused merge.')).toBeTruthy();
    expect(screen.getByText(/there is no bypass/)).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Review exact waiver/ }));
    expect(screen.getAllByText(/Authentication changes require/)).toHaveLength(2);
    expect(screen.getByText(/negative-path test failed at assertion 4/)).toBeTruthy();
    expect(screen.getByLabelText('Reason')).toBeTruthy();
    expect(screen.getByLabelText('Expires')).toBeTruthy();
  });

  it('shows bidi and invisible characters in waiver evidence and affected paths', async () => {
    const hostile = view();
    Object.assign(hostile.waiverCandidates![0], {
      findingEvidence: 'passed \u202eeliaf\u202c check',
      affectedPaths: ['src/auth/\u200blogin.ts', 'src/a.ts\nsrc/b.ts'],
    });
    vi.mocked(api.standards).mockResolvedValue(hostile);
    const { container } = render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver/ }));
    expect(screen.getByText('Evidence: passed \\u202eeliaf\\u202c check')).toBeTruthy();
    expect(container.querySelector('details pre')?.textContent).toBe(
      'src/auth/\\u200blogin.ts\nsrc/a.ts\\u000asrc/b.ts',
    );
    expect(container.textContent).not.toMatch(/[\u200b\u202c\u202e]/);
  });

  it('discards a selected waiver and its reason when the same subject gets new evidence', async () => {
    render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver/ }));
    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'only the first failure' } });
    const next = view();
    Object.assign(next.waiverCandidates![0], {
      candidateId: '01'.repeat(32), findingEvidence: 'replacement run', runId: 'r-new',
    });
    vi.mocked(api.standards).mockResolvedValue(next);
    await act(async () => {
      useKranzStore.setState({ state: { lastSeq: 15 } as MissionState });
    });
    expect(screen.queryByRole('button', { name: /Approve this exact/ })).toBeNull();
    expect(screen.getByText(/waiver evidence changed/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Review exact waiver/ }));
    expect(screen.getByText(/replacement run/)).toBeTruthy();
    expect((screen.getByLabelText('Reason') as HTMLTextAreaElement).value).toBe('');
    expect(api.approveStandardsWaiver).not.toHaveBeenCalled();
  });

  it('echoes the reviewed identity and closes the form on a stale response', async () => {
    vi.mocked(api.approveStandardsWaiver).mockRejectedValue(new ApiError(409, 'review again'));
    render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver/ }));
    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'reviewed' } });
    fireEvent.click(screen.getByRole('button', { name: /Approve this exact/ }));
    expect(await screen.findByText(/review again/)).toBeTruthy();
    expect(api.approveStandardsWaiver).toHaveBeenCalledWith('m-1', expect.objectContaining({
      candidateId: 'ef'.repeat(32), reason: 'reviewed',
    }), { repoId: null, signal: expect.any(AbortSignal) });
    expect(screen.queryByLabelText('Reason')).toBeNull();
    expect(api.standards).toHaveBeenCalledTimes(2);
  });

  it('keeps each candidate draft separate and cancels its pending approval on navigation', async () => {
    const multiple = view();
    const original = multiple.waiverCandidates![0];
    multiple.waiverCandidates!.push({
      ...original,
      candidateId: 'ab'.repeat(32),
      rule: { ...original.rule, id: 'ENG-SEC-008' },
    });
    vi.mocked(api.standards).mockResolvedValue(multiple);
    vi.mocked(api.approveStandardsWaiver).mockImplementation(() => new Promise(() => {}));
    const panel = render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver for ENG-SEC-007/ }));
    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'first only' } });
    fireEvent.change(screen.getByLabelText('Expires'), { target: { value: '2099-02-01T10:00' } });
    fireEvent.click(screen.getByRole('button', { name: /Review exact waiver for ENG-SEC-008/ }));
    expect((screen.getByLabelText('Reason') as HTMLTextAreaElement).value).toBe('');
    expect((screen.getByLabelText('Expires') as HTMLInputElement).value).not.toBe('2099-02-01T10:00');
    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'second only' } });
    fireEvent.click(screen.getByRole('button', { name: /Approve this exact/ }));
    const [id, request, scope] = vi.mocked(api.approveStandardsWaiver).mock.calls[0];
    expect(id).toBe('m-1');
    expect(request.candidateId).toBe('ab'.repeat(32));
    expect(scope?.signal?.aborted).toBe(false);
    panel.unmount();
    expect(scope?.signal?.aborted).toBe(true);
  });

  it('renders nothing for an old mission with no standards', async () => {
    vi.mocked(api.standards).mockResolvedValue({});
    const { container } = render(<StandardsPanel />);
    await vi.waitFor(() => expect(api.standards).toHaveBeenCalledWith('m-1', {
      tokenGate: false, signal: expect.any(AbortSignal),
    }));
    expect(container.textContent).toBe('');
  });

  it('clears the waiver reason and expiry draft when switching missions (DD2)', async () => {
    const { rerender } = render(<StandardsPanel />);
    await screen.findByText('failed: 1');

    fireEvent.click(screen.getByRole('button', { name: /Review exact waiver/ }));
    fireEvent.change(screen.getByLabelText('Reason'), {
      target: { value: 'waiver reason for mission A' },
    });
    fireEvent.change(screen.getByLabelText('Expires'), {
      target: { value: '2026-01-01T00:00' },
    });
    expect((screen.getByLabelText('Reason') as HTMLTextAreaElement).value).toBe(
      'waiver reason for mission A',
    );

    useKranzStore.setState({ missionId: 'm-2' });
    vi.mocked(api.standards).mockResolvedValue(view());
    rerender(<StandardsPanel />);
    await vi.waitFor(() => expect(api.standards).toHaveBeenCalledWith('m-2', {
      tokenGate: false, signal: expect.any(AbortSignal),
    }));
    await screen.findByText('failed: 1');

    expect(screen.queryByLabelText('Reason')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Review exact waiver/ }));
    const reasonInput = screen.getByLabelText('Reason') as HTMLTextAreaElement;
    const expiresInput = screen.getByLabelText('Expires') as HTMLInputElement;
    expect(reasonInput.value).toBe('');
    expect(expiresInput.value).not.toBe('2026-01-01T00:00');
  });

  it('renders findingSubject in the waiver form and warns on hidden or bidi characters across all fields', async () => {
    const hostile = view();
    hostile.coverage!.rules[0].id = 'ENG-SEC-\u200b007';
    hostile.coverage!.rules[0].statement = 'Check \u202ehtua\u202c proof.';
    hostile.coverage!.rules[0].evidence![0].reference = 'flight-rule:ENG-\u200b007';
    hostile.coverage!.rules[0].evidence![0].waiver = {
      seq: 10,
      approver: 'alice\u200b',
      surface: 'rest',
      reason: 'ok',
      expiresAt: '2099-01-01T00:00:00Z',
    };
    hostile.coverage!.drift![0].changedRules = ['ENG-SEC-007 \u202echanged\u202c'];
    Object.assign(hostile.waiverCandidates![0], {
      rule: {
        ...hostile.waiverCandidates![0].rule,
        id: 'ENG-SEC-\u200b007',
        statement: 'Check \u202ehtua\u202c proof.',
      },
      findingSubject: 'flight-rule:ENG-\u200b007',
      findingEvidence: 'failed \u202ekcehc\u202c',
      runId: 'run-\u200b42',
    });
    vi.mocked(api.standards).mockResolvedValue(hostile);
    vi.mocked(api.approveStandardsWaiver).mockRejectedValueOnce(
      new ApiError(400, 'rejected \u202ereason\u202c'),
    );

    const { container } = render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver/ }));

    const form = container.querySelector('.standards-waiver-form');
    expect(form?.textContent).toContain('Subject: flight-rule:ENG-\\u200b007');
    expect(form?.textContent).toContain('Run run-\\u200b42');
    expect(screen.getByRole('status').textContent).toContain('hidden or control characters');
    expect(container.textContent).toContain('waiver by alice\\u200b');
    expect(container.textContent).toContain('ENG-SEC-007 \\u202echanged\\u202c');

    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'reviewed' } });
    fireEvent.click(screen.getByRole('button', { name: /Approve this exact/ }));
    expect(await screen.findByText('rejected \\u202ereason\\u202c')).toBeTruthy();

    expect(container.textContent).not.toMatch(/[\u200b\u202c\u202e]/);
  });

  it('escapes recorded waiver confirmations and omits the hidden-char warning for clean candidates', async () => {
    const base = view();
    const candidate = base.waiverCandidates![0];
    vi.mocked(api.approveStandardsWaiver).mockResolvedValueOnce({
      recorded: true,
      seq: 19,
      rule: { ...candidate.rule, id: 'ENG-SEC-\u200b007', revision: 2 },
      findingSubject: candidate.findingSubject,
      findingEvidence: candidate.findingEvidence,
      runId: candidate.runId,
      affectedPaths: candidate.affectedPaths,
      diffDigest: candidate.diffDigest,
      findingFingerprint: '11'.repeat(32),
    });

    const { container } = render(<StandardsPanel />);
    fireEvent.click(await screen.findByRole('button', { name: /Review exact waiver/ }));
    expect(screen.queryByRole('status')).toBeNull();
    expect(container.querySelector('.standards-waiver-form')?.textContent).toContain(
      'Subject: flight-rule:ENG-SEC-007',
    );

    fireEvent.change(screen.getByLabelText('Reason'), { target: { value: 'approved' } });
    fireEvent.click(screen.getByRole('button', { name: /Approve this exact/ }));
    expect(await screen.findByText(/ENG-SEC-\\u200b007 r2/)).toBeTruthy();
    expect(container.textContent).not.toContain('\u200b');
  });
});
