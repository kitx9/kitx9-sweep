import { expect, it } from 'vitest';
import { formatApiError, isErrorView } from './errors';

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
