import { expect, it } from 'vitest';
import { noticeSections } from './notices';
import { NoticeView } from './events';
const notice = (id: number, fields: Partial<NoticeView> = {}): NoticeView => ({ id, kind: 'changed', event: 1, event_title: 'Party', group: 1, group_name: '', actor_name: '', created: 9999, read: false, count: 1, event_start: 10, event_end: 100, event_status: 'scheduled', ...fields });
it('groups by effective end, not notice time; preserves read flags and handles cancelled/missing/undated events', () => {
  const grouped = noticeSections([notice(1), notice(2, { event_end: 40, read: true }), notice(3, { event_status: 'cancelled' }), notice(4, { event_status: '' }), notice(5, { event_start: 0 })], 50);
  expect(grouped.map(s => [s.title, s.notices.map(n => n.id)])).toEqual([['Upcoming', [1]], ['Past', [2]], ['Cancelled', [3]], ['Other', [4, 5]]]);
  expect(grouped[1].notices[0].read).toBe(true);
  expect(noticeSections([notice(1)], 100)[0].title).toBe('Past');
});
