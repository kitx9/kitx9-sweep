import type { ErrorView, PendingApproval } from './types.gen';

/**
 * Whether a result is the `pending@1` document: the plan is waiting for a
 * human approval. This is a state to show, not an error.
 */
export function isPendingApproval(result: unknown): result is PendingApproval {
  return (
    typeof result === 'object' &&
    result !== null &&
    'code' in result &&
    (result as PendingApproval).code === 'pending_approval' &&
    'confirmation_code' in result
  );
}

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
