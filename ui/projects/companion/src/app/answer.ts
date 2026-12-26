import { Component, computed, effect, inject, Injectable, input, OnDestroy, OnInit, signal, untracked } from '@angular/core';
import { Router } from '@angular/router';
import { answerLine, latestFor, Outbox, parseLink, PersonalLink, RelayChoice, RelayClient, RelayError, signCommand, tell } from 'party-core';
import { Data } from './app';

const STORED = 'party.link';

/** Who this browser belongs to: the personal link it was opened with. */
@Injectable({ providedIn: 'root' })
export class Identity {
  private readonly data = inject(Data);
  readonly link = signal<PersonalLink | null>(this.load());
  /** Null without a mailbox, or with a link from before there was one. */
  readonly client = computed(() => {
    const link = this.link();
    const m = this.data.snapshot()?.manifest;
    return link?.token && m?.relay && m.relay_box ? new RelayClient(m.relay, m.relay_box, link) : null;
  });
  readonly canAnswer = computed(() => this.client() !== null);

  private load(): PersonalLink | null {
    try {
      return parseLink(localStorage.getItem(STORED) ?? '');
    } catch {
      return null; // storage is blocked
    }
  }

  open(raw: string): boolean {
    const link = parseLink(raw);
    if (!link) return false;
    this.link.set(link);
    try {
      localStorage.setItem(STORED, raw);
    } catch {
      // It still works until this page closes.
    }
    return true;
  }

  forget(): void {
    this.link.set(null);
    try {
      localStorage.removeItem(STORED);
    } catch {
      // Nothing was stored.
    }
  }
}

/** `#/k/<link>[/<event>]`: keeps the link, and takes it out of the address bar. */
@Component({
  selector: 'party-link-page',
  template: `@if (bad()) { <p class="card error" role="alert">That link isn't complete. Open it again from the message it came in.</p> }`,
})
export class LinkPage implements OnInit {
  private readonly me = inject(Identity);
  private readonly router = inject(Router);
  readonly link = input('');
  readonly event = input('');
  readonly bad = signal(false);

  ngOnInit(): void {
    if (!this.me.open(this.link())) this.bad.set(true);
    const to = /^\d+$/.test(this.event()) ? ['/event', this.event()] : ['/'];
    if (!this.bad()) void this.router.navigate(to, { replaceUrl: true });
  }
}

/** "Are you coming?", for someone who opened their personal link. */
@Component({
  selector: 'party-answer',
  template: `
    @if (me.canAnswer()) {
      <h2>Are you coming?</h2>
      @if (open()) {
        <div class="actions">
          @for (c of choices; track c.answer) {
            <button type="button" [class.secondary]="chosen() !== c.answer" [attr.aria-pressed]="chosen() === c.answer" [disabled]="busy()" (click)="send(c.answer)">{{ c.label }}</button>
          }
        </div>
      }
      <p role="status" aria-live="polite">
        @if (error()) { <span class="error">{{ error() }}</span> }
        @else if (told(); as t) { <span [class.error]="t.state === 'problem'">{{ t.text }}</span> }
      </p>
      @if (waiting() && seen(); as s) { <p class="aside">{{ s }}</p> }
      @if (error() && attempt) { <button type="button" class="secondary" [disabled]="busy()" (click)="deliver()">Try again</button> }
    } @else if (me.link() && !me.link()!.token) {
      <p class="aside">Your link is from before you could answer here. Ask for a new one.</p>
    }
  `,
})
export class AnswerPanel implements OnDestroy {
  readonly me = inject(Identity);
  readonly event = input.required<number>();
  readonly open = input(false);
  readonly choices: { answer: RelayChoice; label: string }[] = [
    { answer: 'going', label: 'Going' },
    { answer: 'maybe', label: 'Maybe' },
    { answer: 'no', label: "Can't make it" },
  ];
  readonly busy = signal(false);
  readonly error = signal('');
  private readonly outbox = signal<Outbox | null>(null);
  private readonly message = computed(() => latestFor(this.outbox()?.messages ?? [], this.event()));
  readonly told = computed(() => { const m = this.message(); return m ? tell(m) : null; });
  readonly waiting = computed(() => this.told()?.state === 'waiting');
  /** The answer the house confirmed, never one that is only sent. */
  readonly chosen = computed(() => {
    const m = this.message();
    if (m?.status !== 'done') return '';
    return this.choices.find((c) => (m.result ?? '').includes(`"answer":"${c.answer}"`))?.answer ?? '';
  });
  readonly seen = computed(() => {
    const at = this.outbox()?.board_last_seen;
    if (!at) return "The house hasn't checked its mailbox yet.";
    const mins = Math.round((Date.now() - at) / 60_000);
    return mins < 2 ? 'The house checks about twice a minute.' : `The house last checked ${mins} minutes ago. Your answer will wait up to a week.`;
  });
  /** Kept until it arrives, so that a retry is the same message. */
  attempt: { id: string; body: string } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    // Once there is a mailbox to ask, show earlier answers.
    effect(() => {
      const client = this.me.client();
      this.event();
      clearTimeout(this.timer);
      if (client) untracked(() => void this.refresh());
    });
  }

  ngOnDestroy(): void {
    clearTimeout(this.timer);
  }

  async send(answer: RelayChoice): Promise<void> {
    const link = this.me.link();
    if (!link) return;
    const id = crypto.randomUUID();
    this.attempt = { id, body: await signCommand(link, id, answerLine(this.event(), answer), Math.floor(Date.now() / 1000)) };
    await this.deliver();
  }

  async deliver(): Promise<void> {
    const client = this.me.client();
    const attempt = this.attempt;
    if (!client || !attempt) return;
    this.busy.set(true);
    this.error.set('');
    try {
      await client.send(attempt.id, attempt.body);
      this.attempt = null;
      await this.refresh();
    } catch (e) {
      this.error.set(e instanceof RelayError ? e.message : 'Something went wrong. Try again.');
    } finally {
      this.busy.set(false);
    }
  }

  private async refresh(): Promise<void> {
    clearTimeout(this.timer);
    try {
      const outbox = await this.me.client()?.list();
      if (!outbox) return;
      this.outbox.set(outbox);
      // The mailbox says when asking again is worthwhile.
      if (outbox.poll_after_s) this.timer = setTimeout(() => void this.refresh(), outbox.poll_after_s * 1000);
    } catch (e) {
      this.error.set(e instanceof RelayError ? e.message : 'Something went wrong. Try again.');
    }
  }
}
