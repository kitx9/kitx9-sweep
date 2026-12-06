import type { ErrorView } from './types.gen';

export function isErrorView(err: unknown): err is ErrorView {
  return (
    typeof err === 'object' &&
    err !== null &&
    'code' in err &&
    'message' in err &&
    typeof (err as ErrorView).code === 'string' &&
    typeof (err as ErrorView).message === 'string'
  );
}

export function formatApiError(err: unknown, fallback: string): string {
  if (isErrorView(err)) {
    return `${err.message} (${err.code})`;
  }
  if (err instanceof Error && err.message) {
    return err.message;
  }
  if (typeof err === 'string' && err.length > 0) {
    return err;
  }
  return fallback;
}
