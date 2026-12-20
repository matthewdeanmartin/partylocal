import { describe, expect, it } from 'vitest';
import { overlapsDay, weekSegment } from './calendar';

const day = (d: number, hour = 0, minute = 0) => new Date(2026, 9, d, hour, minute);
const secs = (date: Date) => date.getTime() / 1000;

describe('multi-day calendar layout', () => {
  it('shows a two-day event on every intersected day without overflowing', () => {
    const event = { start: secs(day(27, 21)), end: secs(day(29, 21)) };
    for (const d of [27, 28, 29]) {
      expect(overlapsDay(event, day(d))).toBe(true);
      const segment = weekSegment(event, day(d));
      expect(segment.top).toBeGreaterThanOrEqual(0);
      expect(segment.height).toBeGreaterThanOrEqual(22);
      expect(segment.top + segment.height).toBeLessThanOrEqual(17 * 36);
    }
    expect(weekSegment(event, day(28))).toEqual({ top: 0, height: 610 });
    expect(overlapsDay(event, day(30))).toBe(false);
  });
  it('treats midnight as an exclusive end and defaults missing ends', () => {
    const event = { start: secs(day(27, 22)), end: secs(day(28)) };
    expect(overlapsDay(event, day(28))).toBe(false);
    expect(overlapsDay({ ...event, end: 0 }, day(28))).toBe(true);
    expect(overlapsDay({ start: 0, end: 0 }, day(27))).toBe(false);
  });
  it('keeps late-night and pre-grid events inside the column', () => {
    for (const hour of [2, 23]) {
      const event = { start: secs(day(27, hour, 59)), end: 0 };
      const segment = weekSegment(event, day(27));
      expect(segment.top + segment.height).toBeLessThanOrEqual(612);
      expect(segment.height).toBeGreaterThanOrEqual(22);
    }
  });
  it('uses local midnight boundaries on daylight-saving transition days', () => {
    const start = new Date(2026, 10, 1); const end = new Date(2026, 10, 2);
    const event = { start: secs(start), end: secs(end) };
    expect(overlapsDay(event, start)).toBe(true);
    expect(overlapsDay(event, end)).toBe(false);
    expect(weekSegment(event, start)).toEqual({ top: 0, height: 610 });
  });
});
