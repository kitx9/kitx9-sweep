import { mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import type { RunEntry } from '../../api/types.gen';
import EntryStateBadge from './EntryStateBadge.vue';

const ticket = { original_path: '/a', trash_path: '/t/a', trashed_at: 1, bytes_reclaimable: 1024 };

function badge(entry: RunEntry) {
  const el = mount(EntryStateBadge, { props: { entry } });
  return { tone: el.find('[data-tone]').attributes('data-tone'), text: el.text() };
}

describe('EntryStateBadge', () => {
  it('marks an item still in trash as pending', () => {
    expect(badge({ item_id: 'i', path: '/a', outcome: 'trashed', ticket })).toEqual({
      tone: 'pending',
      text: 'Trashed (1.02 KB)',
    });
  });
  it('marks restored, purged and left-in-trash items', () => {
    const at = 2;
    expect(badge({ item_id: 'i', path: '/a', outcome: 'trashed', ticket: { ...ticket, state: { kind: 'restored', at } } }).tone).toBe('ok');
    expect(badge({ item_id: 'i', path: '/a', outcome: 'trashed', ticket: { ...ticket, state: { kind: 'purged', at, freed_bytes: 1024 } } }).text).toBe('Purged');
    expect(badge({ item_id: 'i', path: '/a', outcome: 'failed', code: 'io' }).tone).toBe('danger');
  });
});
