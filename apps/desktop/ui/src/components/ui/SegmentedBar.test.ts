import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { currentLang } from '../../i18n';
import SegmentedBar from './SegmentedBar.vue';
import type { Segment } from './types';

const GiB = 1024 ** 3;

beforeEach(() => {
  currentLang.value = 'en';
});

function widths(wrapper: ReturnType<typeof mount>) {
  return wrapper
    .findAll('[data-part="bar"] > span')
    .map((s) => [s.attributes('data-key'), s.attributes('style')]);
}

describe('SegmentedBar', () => {
  const segments: Segment[] = [
    { key: 'used', label: 'Used', bytes: 50 * GiB, tone: 'muted' },
    { key: 'reclaimable', label: 'Reclaimable', bytes: 20 * GiB, tone: 'accent', estimate: true },
    { key: 'trash', label: 'Pending in trash', bytes: 5 * GiB, tone: 'pending' },
    { key: 'free', label: 'Free', bytes: 25 * GiB, tone: 'free' },
  ];

  it('sizes each segment as its share of the total', () => {
    const w = mount(SegmentedBar, { props: { segments, total: 100 * GiB } });
    expect(widths(w)).toEqual([
      ['used', 'width: 50%;'],
      ['reclaimable', 'width: 20%;'],
      ['trash', 'width: 5%;'],
      ['free', 'width: 25%;'],
    ]);
  });

  it('colours segments by tone', () => {
    const w = mount(SegmentedBar, { props: { segments, total: 100 * GiB } });
    const classes = w.findAll('[data-part="bar"] > span').map((s) => s.classes());
    expect(classes[0]).toContain('bg-fill-muted');
    expect(classes[1]).toContain('bg-accent');
    expect(classes[2]).toContain('bg-pending-solid');
    expect(classes[3]).toContain('bg-fill-free');
  });

  it('lists every value in the legend, with ~ on estimates', () => {
    const w = mount(SegmentedBar, { props: { segments, total: 100 * GiB } });
    const legend = w.findAll('[data-part="legend"] li').map((li) => li.text());
    expect(legend).toEqual([
      'Used50.0 GiB',
      'Reclaimable~20.0 GiB',
      'Pending in trash5.0 GiB',
      'Free25.0 GiB',
    ]);
  });

  it('gives the bar an accessible label with every value', () => {
    const w = mount(SegmentedBar, {
      props: { segments, total: 100 * GiB, label: 'Disk', showTotal: true },
    });
    const bar = w.find('[data-part="bar"]');
    expect(bar.attributes('role')).toBe('img');
    expect(bar.attributes('aria-label')).toBe(
      'Disk. Used: 50.0 GiB, Reclaimable: ~20.0 GiB, Pending in trash: 5.0 GiB, Free: 25.0 GiB, Total 100.0 GiB',
    );
    // The legend repeats the bar visually and stays out of the reading order.
    expect(w.find('figcaption').attributes('aria-hidden')).toBe('true');
  });

  it('leaves uncovered space as an unlabelled track', () => {
    const w = mount(SegmentedBar, {
      props: { segments: [{ key: 'a', label: 'A', bytes: 10, tone: 'accent' }], total: 40 },
    });
    expect(widths(w)).toEqual([['a', 'width: 25%;']]);
    expect(w.findAll('[data-part="legend"] li')).toHaveLength(1);
  });

  it('scales to the sum when segments exceed the total', () => {
    const w = mount(SegmentedBar, {
      props: {
        segments: [
          { key: 'a', label: 'A', bytes: 30, tone: 'accent' },
          { key: 'b', label: 'B', bytes: 10, tone: 'muted' },
        ],
        total: 20,
      },
    });
    expect(widths(w)).toEqual([
      ['a', 'width: 75%;'],
      ['b', 'width: 25%;'],
    ]);
  });

  it('draws nothing for empty or zero segments but keeps them in the legend', () => {
    const w = mount(SegmentedBar, {
      props: { segments: [{ key: 'z', label: 'Zero', bytes: 0, tone: 'pending' }], total: 0 },
    });
    expect(widths(w)).toEqual([]);
    expect(w.find('[data-part="legend"]').text()).toContain('Zero0 B');
  });
});
