import { shallowRef } from 'vue';

/**
 * The slot in the window toolbar where the current page puts its actions.
 * AppHeader sets it while mounted; `PageHeader` teleports its `actions` there.
 * Without the shell (a page mounted alone, as in tests) it stays `null` and the
 * page keeps its actions inline.
 */
export const toolbarActions = shallowRef<HTMLElement | null>(null);
