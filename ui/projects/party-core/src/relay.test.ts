import { describe, expect, it } from 'vitest';
import { answerLine, latestFor, parseLink, RelayClient, RelayMessage, signCommand, tell } from './relay';

const KEY = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f';
const SIGNATURE = '3ln89KPGyYojfBXZMwddIouBEafGgn104mZzP4HOEz0';

const message = (over: Partial<RelayMessage>): RelayMessage => ({
  id: 'a', status: 'queued', body: '{"v":1,"line":"rsvp E7 going"}', result: null, created_at: 0, ...over,
});

describe('personal links', () => {
  it('carry a person, a key and leave to send', () => {
    expect(parseLink(`12.${KEY}.3.${SIGNATURE}`)).toEqual({ person: '12', key: KEY, token: `12.3.${SIGNATURE}` });
    expect(parseLink(`12.${KEY}`)).toEqual({ person: '12', key: KEY, token: '' });
  });
  it.each(['', '12', `0.${KEY}`, `12.${KEY.slice(1)}`, `12.${KEY}.3`, `12.${KEY}.3.short`, `x.${KEY}`])('refuse %s', (raw) => {
    expect(parseLink(raw)).toBeNull();
  });
});

describe('signing', () => {
  it('matches the board (the same vector is in api/src/relay.rs)', async () => {
    const link = parseLink(`12.${KEY}`)!;
    const body = JSON.parse(await signCommand(link, '0123456789abcdef', answerLine(7, 'going'), 1_800_000_000)) as Record<string, unknown>;
    expect(body).toEqual({
      v: 1, line: 'rsvp E7 going', t: 1_800_000_000,
      mac: '39c7bf378377fc41f3eb64613db9d29d73120d8667e78a2de56a364bde62aa1b',
    });
  });
});

describe('what people are told', () => {
  it('never calls a sent answer confirmed', () => {
    expect(tell(message({})).state).toBe('waiting');
    expect(tell(message({ status: 'collected' })).state).toBe('waiting');
    expect(tell(message({ status: 'done', result: '{"answer":"going"}' }))).toEqual({ state: 'ok', text: "You're going." });
  });
  it('reports the outcome, not the wish', () => {
    expect(tell(message({ status: 'done', result: '{"answer":"waitlist"}' })).text).toContain('waiting list');
    expect(tell(message({ status: 'refused', result: '{"code":"locked"}' })).text).toContain('closed');
    expect(tell(message({ status: 'refused', result: 'nonsense' })).state).toBe('problem');
    expect(tell(message({ status: 'no_answer' })).text).toContain('never replied');
  });
  it('finds the newest answer for exactly this event', () => {
    const list = [message({ id: 'x', body: '{"line":"rsvp E70 no"}' }), message({ id: 'new' }), message({ id: 'old' }), message({ id: 'bad', body: '?' })];
    expect(latestFor(list, 7)?.id).toBe('new');
    expect(latestFor(list, 8)).toBeUndefined();
  });
});

describe('the mailbox client', () => {
  it('sends the token and never the key', async () => {
    const calls: [string, RequestInit][] = [];
    const link = parseLink(`12.${KEY}.3.${SIGNATURE}`)!;
    const client = new RelayClient('https://m.example', 'party', link, async (u, i) => {
      calls.push([String(u), i!]);
      return new Response('{"messages":[],"board_last_seen":null,"poll_after_s":null}');
    });
    await client.send('id-0123456789abcdef', await signCommand(link, 'id-0123456789abcdef', 'rsvp E7 no', 1));
    expect(calls[0][0]).toBe('https://m.example/v1/party/messages');
    expect(JSON.stringify(calls)).toContain(SIGNATURE);
    expect(JSON.stringify(calls)).not.toContain(KEY);
  });
  it('explains refusals', async () => {
    const link = parseLink(`12.${KEY}.3.${SIGNATURE}`)!;
    const at = (status: number) => new RelayClient('https://m.example', 'party', link, async () => new Response('{}', { status })).list();
    await expect(at(401)).rejects.toThrow('replaced');
    await expect(at(429)).rejects.toThrow('Too many');
    await expect(new RelayClient('x', 'party', link, async () => { throw new TypeError('offline'); }).list()).rejects.toThrow('reach the mailbox');
  });
});
