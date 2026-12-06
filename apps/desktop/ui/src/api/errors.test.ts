import { expect, it } from 'vitest';
import { formatApiError, isErrorView, isPendingApproval } from './errors';

it('identifies serialized ErrorView objects', () => {
  const err = {
    schema: 'kitx9-sweep/error@3',
    code: 'not_found',
    exit_code: 1,
    message: 'Not found',
  };
  expect(isErrorView(err)).toBe(true);
  expect(formatApiError(err, 'fallback')).toBe('Not found (not_found)');
});

it('falls back gracefully for non-ErrorView errors', () => {
  expect(isErrorView(null)).toBe(false);
  expect(formatApiError(new Error('boom'), 'fallback')).toBe('boom');
  expect(formatApiError('plain error', 'fallback')).toBe('plain error');
  expect(formatApiError({}, 'fallback')).toBe('fallback');
});

it('tells the pending@1 document apart from a report and an error', () => {
  const pending = {
    schema: 'kitx9-sweep/pending@1',
    code: 'pending_approval',
    plan_hash: 'a'.repeat(64),
    confirmation_code: 'AAAA',
    how: `kitx9-sweep approve ${'a'.repeat(64)}`,
  };
  expect(isPendingApproval(pending)).toBe(true);
  expect(
    isPendingApproval({ schema: 's', run_id: 'r', status: 'completed', freed_now: 0, pending_trash: 0, skipped: [] }),
  ).toBe(false);
  expect(isPendingApproval({ code: 'not_found', message: 'x' })).toBe(false);
  expect(isPendingApproval(null)).toBe(false);
});
