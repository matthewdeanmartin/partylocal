// Answering through the mailbox (spec/08-relay.md). The board trusts a
// message only if it is signed with the person's own key, which stays in
// the open page: the mailbox gets the signature, never the key.

/** What a personal link holds. */
export interface PersonalLink {
  person: string;
  /** 64 hex digits. */
  key: string;
  /** Lets this person leave a message; '' in links made before the mailbox. */
  token: string;
}

export type RelayStatus = 'queued' | 'collected' | 'done' | 'refused' | 'expired' | 'no_answer';

export interface RelayMessage {
  id: string;
  status: RelayStatus;
  body: string;
  result: string | null;
  created_at: number;
}

export interface Outbox {
  messages: RelayMessage[];
  /** Milliseconds, or null if the board never looked. */
  board_last_seen: number | null;
  /** Seconds, or null when nothing is waiting. */
  poll_after_s: number | null;
}

export type RelayChoice = 'going' | 'maybe' | 'no';

/** Reads `<person>.<key>[.<generation>.<signature>]` from a link. */
export function parseLink(raw: string): PersonalLink | null {
  const m = /^([1-9]\d{0,9})\.([0-9a-f]{64})(?:\.(\d{1,9}\.[A-Za-z0-9_-]{43}))?$/.exec(raw);
  return m ? { person: m[1], key: m[2], token: m[3] ? `${m[1]}.${m[3]}` : '' } : null;
}

function unhex(hex: string): Uint8Array<ArrayBuffer> {
  return Uint8Array.from({ length: hex.length / 2 }, (_, i) => parseInt(hex.slice(i * 2, i * 2 + 2), 16));
}

/** The message body for one command line, signed over everything that matters. */
export async function signCommand(link: PersonalLink, id: string, line: string, seconds: number): Promise<string> {
  const text = `party.v1.command\n${link.person}\n${id}\n${seconds}\n${line}`;
  const key = await crypto.subtle.importKey('raw', unhex(link.key), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  const mac = new Uint8Array(await crypto.subtle.sign('HMAC', key, new TextEncoder().encode(text)));
  return JSON.stringify({ v: 1, line, t: seconds, mac: Array.from(mac, (b) => b.toString(16).padStart(2, '0')).join('') });
}

export const answerLine = (event: number, answer: RelayChoice): string => `rsvp E${event} ${answer}`;

function json(text: string | null): Record<string, unknown> {
  try {
    const v: unknown = JSON.parse(text ?? '');
    return v && typeof v === 'object' ? (v as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/** The newest message about `event`; the mailbox lists newest first. */
export function latestFor(messages: RelayMessage[], event: number): RelayMessage | undefined {
  return messages.find((m) => new RegExp(`^rsvp E${event} `).test(String(json(m.body)['line'] ?? '')));
}

const ANSWERS: Record<string, string> = {
  going: "You're going.",
  maybe: "You're down as a maybe.",
  no: "You're not going.",
  waitlist: "It's full, so you're on the waiting list.",
};

const REASONS: Record<string, string> = {
  bad_link: 'Your link has been replaced. Ask the host for a new one.',
  not_found: "That event isn't there any more, or you're not invited.",
  not_allowed: 'Only people who are invited, or in the group, can answer.',
  locked: 'Answers for this event are closed. Ask the host.',
  clock: "This device's clock is wrong. Set it and try again.",
  stale: 'That took too long to arrive. Please answer again.',
  superseded: 'You gave a newer answer already.',
  too_many_guests: "That's more guests than this event allows.",
};

export interface Told {
  text: string;
  /** Whether to keep asking, and whether the person should do something. */
  state: 'waiting' | 'ok' | 'problem';
}

/** One message's state in words. "Sent" and "confirmed" are never mixed up. */
export function tell(m: RelayMessage): Told {
  const r = json(m.result);
  switch (m.status) {
    case 'queued':
      return { state: 'waiting', text: 'Sent. Waiting for the house to pick it up.' };
    case 'collected':
      return { state: 'waiting', text: 'The house has it and is working on it.' };
    case 'done':
      return { state: 'ok', text: ANSWERS[String(r['answer'])] ?? 'The house has your answer.' };
    case 'refused':
      return { state: 'problem', text: REASONS[String(r['code'])] ?? "The house couldn't do that. Ask the host." };
    case 'expired':
      return { state: 'problem', text: "The house never picked this up, so it didn't count. Please answer again." };
    default:
      return { state: 'problem', text: "The house got this but never replied. Ask the host whether it counted." };
  }
}

export class RelayError extends Error {}

/** The mailbox's two calls for a person. */
export class RelayClient {
  constructor(
    private readonly url: string,
    private readonly box: string,
    private readonly link: PersonalLink,
    private readonly fetcher: typeof fetch = (u, i) => fetch(u, i),
  ) {}

  private async call(init?: RequestInit): Promise<Outbox> {
    let r: Response;
    try {
      r = await this.fetcher(`${this.url}/v1/${this.box}/messages`, {
        ...init,
        headers: { Authorization: `Bearer ${this.link.token}`, ...(init?.body ? { 'Content-Type': 'application/json' } : {}) },
        cache: 'no-store',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
      });
    } catch {
      throw new RelayError("Couldn't reach the mailbox. Check your connection and try again.");
    }
    if (r.ok) return (await r.json()) as Outbox;
    if (r.status === 401) throw new RelayError(REASONS['bad_link']);
    if (r.status === 429) throw new RelayError('Too many answers for now. Try again in a little while.');
    throw new RelayError(`The mailbox had a problem (${r.status}). Try again later.`);
  }

  list(): Promise<Outbox> {
    return this.call();
  }

  /** Sending the same id and body again is safe, so a retry can't answer twice. */
  send(id: string, body: string): Promise<Outbox> {
    return this.call({ method: 'POST', body: JSON.stringify({ id, body }) });
  }
}
