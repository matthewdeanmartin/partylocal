import type { EventSummary } from './events';

type Interval = Pick<EventSummary, 'start' | 'end'>;

/** End is exclusive; an omitted end uses the same three-hour default as the board. */
export function overlapsDay(event: Interval, day: Date): boolean {
  if (!event.start) return false;
  const first = new Date(day); first.setHours(0, 0, 0, 0);
  const next = new Date(first); next.setDate(next.getDate() + 1);
  return event.start * 1000 < next.getTime() && endOf(event) * 1000 > first.getTime();
}

function endOf(event: Interval): number {
  return event.end > event.start ? event.end : event.start + 3 * 3600;
}

/** Clip each day's segment to the 07:00–24:00 grid, including the minimum hit target. */
export function weekSegment(event: Interval, day: Date): { top: number; height: number } {
  const first = new Date(day); first.setHours(0, 0, 0, 0);
  const next = new Date(first); next.setDate(next.getDate() + 1);
  const hour = (seconds: number) => {
    const date = new Date(seconds * 1000);
    if (date <= first) return 0;
    if (date >= next) return 24;
    return date.getHours() + date.getMinutes() / 60;
  };
  const total = 17 * 36;
  const top = Math.min(total - 22, Math.max(0, (hour(event.start) - 7) * 36));
  const bottom = Math.min(total, Math.max(0, (hour(endOf(event)) - 7) * 36));
  return { top, height: Math.min(total - top, Math.max(22, bottom - top - 2)) };
}
