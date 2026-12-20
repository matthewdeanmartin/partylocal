import { NoticeView } from './events';

/** Event time, never notification creation time. Unknown dates stay explicit. */
export function noticeSections(notices: NoticeView[], now = Date.now() / 1000) {
  const sections = ['Upcoming', 'Past', 'Cancelled', 'Other'].map(title => ({ title, notices: [] as NoticeView[] }));
  for (const notice of notices) {
    const section = notice.event_status === 'cancelled' ? 2
      : !notice.event || !notice.event_start || !notice.event_status ? 3
      : (notice.event_end ?? 0) <= now ? 1 : 0;
    sections[section].notices.push(notice);
  }
  return sections.filter(section => section.notices.length);
}
