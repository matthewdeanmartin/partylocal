import { Component, inject, OnInit, signal } from '@angular/core';
import { BotView, day, InboxEntry, JobView, MailView, Provider, PublishView, RelayView } from 'party-core';
import { Api, problem } from '../api';
import { value } from './auth';

/**
 * Admin → channels: email (Brevo), the Mastodon bot, sign-in instances,
 * publication to the companion site, and what went out. Secrets are
 * write-only: the board shows their last four characters.
 */
@Component({
  selector: 'party-channels',
  template: `
    <h1>Channels</h1>
    @if (error()) { <p class="error card" role="alert">{{ error() }}</p> }

    <section class="card">
      <h2>Email (Brevo)</h2>
      @if (mail(); as m) {
        <p>State: <strong>{{ m.state }}</strong>@if (m.sender_email) { · from {{ m.sender_email }} }@if (m.key_hint) { · key {{ m.key_hint }} }
          @if (m.state === 'ready') { · {{ m.sent_today }}/{{ m.daily_cap }} today }</p>
        @if (m.error) { <p class="error">{{ m.error }}</p> }
      }
      <form (submit)="saveMail($event)">
        <label>API key <small>xkeysib-…, from Brevo → SMTP &amp; API</small> <input autocomplete="off" (input)="mailKey.set(v($event))" /></label>
        <label>Sender <small>a verified Brevo sender; empty = the first</small> <input type="email" [value]="mailFrom()" (input)="mailFrom.set(v($event))" /></label>
        <label>Sender name <input [value]="mailName()" (input)="mailName.set(v($event))" /></label>
        <div class="actions">
          <button type="submit" [disabled]="!mailKey()">Save and check</button>
          @if (mail()?.state !== 'off') { <button type="button" class="secondary" (click)="remove('mail')">Turn off</button> }
        </div>
      </form>
    </section>

    <section class="card">
      <h2>Mastodon bot</h2>
      @if (bot()?.state !== 'off') { <button type="button" class="secondary" (click)="checkBot()">Check saved bot credentials again</button> }
      <p>Credential checks verify account identity only. Delivery below shows whether posts were accepted. Long messages are sent as reply threads.</p>
      <p>Posts public event and group activity publicly. Private activity goes only to authorized people with linked accounts and Mastodon messages enabled.</p>
      @if (bot(); as b) {
        <p>State: <strong>{{ b.state }}</strong>@if (b.handle) { · {{ b.handle }} }@if (b.token_hint) { · token {{ b.token_hint }} }
          @if (b.last_poll) { · last checked {{ day(b.last_poll) }} }</p>
        @if (b.error) { <p class="error">{{ b.error }}</p> }
      }
      <form (submit)="saveBot($event)">
        <label>Instance <input placeholder="mastodon.social" [value]="botInstance()" (input)="botInstance.set(v($event))" /></label>
        <label>Bot certificate <small>Choose each time you save; the board does not return this setting.</small><select required [value]="botTrust()" (change)="botTrust.set(v($event))"><option value="" disabled>Choose certificate trust</option><option value="public">public</option><option value="household">household CA</option></select></label>
        <label>Access token <small>from the bot account's Development page: read:accounts (or profile), read:notifications, read:statuses, write:statuses</small>
          <input autocomplete="off" (input)="botToken.set(v($event))" /></label>
        <label class="switch"><input type="checkbox" [checked]="botCommands()" (change)="botCommands.set(!botCommands())" /> Answer commands sent by DM</label>
        <label>Check every <input type="number" min="30" max="600" [value]="botPoll()" (input)="botPoll.set(+v($event))" /> seconds</label>
        <div class="actions">
          <button type="submit">Save and check</button>
          @if (bot()?.state !== 'off') { <button type="button" class="secondary" (click)="remove('bot')">Turn off</button> }
        </div>
      </form>
      @if (inbox().length) {
        <h3>Recent commands</h3>
        <ul class="outbox">
          @for (e of inbox(); track $index) { <li><small>{{ e.from }}</small> {{ e.text }} → {{ e.result }}</li> }
        </ul>
      }
    </section>

    <section class="card">
      <h2>Sign in with Mastodon</h2>
      <ul class="accounts">
        @for (p of providers(); track p.id) {
          <li><div><strong>{{ p.name }}</strong> <small>{{ p.base }} · {{ p.trust }}</small></div>
            <div class="actions"><button type="button" class="secondary" (click)="deleteProvider(p.id)">Remove</button></div></li>
        }
      </ul>
      <form class="row" (submit)="addProvider($event)">
        <label>Button name <small>optional; defaults to the instance</small><input [value]="providerName()" (input)="providerName.set(v($event))" /></label>
        <label>Instance <input placeholder="mastodon.social" [value]="providerBase()" (input)="providerBase.set(v($event))" /></label>
        <label>Certificate <select (change)="providerTrust.set(v($event))"><option value="public">public</option><option value="household">household CA</option></select></label>
        <button type="submit" class="secondary">Add</button>
      </form>
    </section>

    <section class="card">
      <h2>Companion site (GitHub Pages)</h2>
      @if (publish(); as p) {
        <p>State: <strong>{{ p.state }}</strong>@if (p.repo) { · {{ p.repo }} ({{ p.branch }}) }@if (p.last_published) { · published {{ day(p.last_published) }}, generation {{ p.generation }}, {{ p.files }} files }</p>
        @if (p.last_error) { <p class="error">{{ p.last_error }}</p> }
      }
      <form (submit)="savePublish($event)">
        <label>Data repo <small>owner/name, e.g. ourparty/party-data</small> <input [value]="repo()" (input)="repo.set(v($event))" /></label>
        <label>Branch <input [value]="branch()" (input)="branch.set(v($event))" /></label>
        <label>Token <small>fine-grained, Contents read/write on that repo only</small> <input autocomplete="off" (input)="ghToken.set(v($event))" /></label>
        <label>Site address <small>https://ourparty.github.io/party-site/</small> <input [value]="site()" (input)="site.set(v($event))" /></label>
        <label>Publish at most every <input type="number" min="10" max="1440" [value]="every()" (input)="every.set(+v($event))" /> minutes</label>
        <div class="actions">
          <button type="submit">Save</button>
          @if (publish()?.state !== 'off') {
            <button type="button" class="secondary" (click)="publishNow()">Publish now</button>
            <button type="button" class="secondary" (click)="remove('publish')">Turn off</button>
          }
        </div>
      </form>
      <p class="aside">Only public groups' public events are published, without addresses. See the install guide for the GitHub side.</p>
    </section>

    <section class="card">
      <h2>Mailbox (Cloudflare)</h2>
      <p>Lets people answer from outside with only their personal link. The board collects their answers; nobody connects to it.</p>
      @if (relay(); as r) {
        <p>State: <strong>{{ r.state }}</strong>@if (r.url) { · {{ r.url }} ({{ r.box_name }}) }@if (r.key_hint) { · key {{ r.key_hint }} }@if (r.last_poll) { · last checked {{ day(r.last_poll) }} }</p>
        @if (r.error) { <p class="error">{{ r.error }}</p> }
      }
      <form (submit)="saveRelay($event)">
        <label>Address <small>https://mailbox.you.workers.dev</small> <input [value]="relayUrl()" (input)="relayUrl.set(v($event))" /></label>
        <label>Box <input [value]="relayBox()" (input)="relayBox.set(v($event))" /></label>
        <label>Box key <small>64 hex digits, from make keys; empty = keep the current one</small> <input autocomplete="off" (input)="relayKey.set(v($event))" /></label>
        <label>Check every <input type="number" min="15" max="600" [value]="relayPoll()" (input)="relayPoll.set(+v($event))" /> seconds</label>
        <div class="actions">
          <button type="submit" [disabled]="!relayUrl()">Save</button>
          @if (relay()?.state !== 'off') { <button type="button" class="secondary" (click)="remove('relay')">Turn off</button> }
        </div>
      </form>
      <p class="aside">Needs the companion site above. Copy personal links again after setting this up: older copies can't send answers.</p>
    </section>

    <section class="card">
      <h2>Delivery</h2>
      @if (dropped()) { <p class="error">{{ dropped() }} notification(s) dropped: the queue was full.</p> }
        <div class="delivery-grid" role="table" aria-label="Delivery queue">
        <div class="delivery-row delivery-heading" role="row"><div role="columnheader">Action</div><div role="columnheader">Delivery</div></div>
        @for (j of jobs(); track j.id) {
          <div class="delivery-row" role="row">
            <div role="cell" class="delivery-action">
              @if (j.state === 'failed') { <button type="button" class="secondary" [disabled]="retrying().includes(j.id)" (click)="retry(j.id)" [attr.aria-label]="'Retry delivery ' + j.id">{{ retrying().includes(j.id) ? 'Retrying…' : 'Retry' }}</button> }
              @else { <span class="aside">—</span> }
            </div>
            <div role="cell" class="delivery-detail"><small>{{ day(j.created) }} · {{ j.kind }} · <strong>{{ j.state }}</strong></small>
              <div>@if (j.to) { <span>{{ j.to }}: </span> }{{ j.subject }}</div>
              @if (j.error) { <p class="error">{{ j.error }}</p> }
            </div>
          </div>
        } @empty { <p class="aside">Nothing sent yet.</p> }
      </div>
    </section>
  `,
  styles: [`
    .delivery-grid { width: 100%; }
    .delivery-row { display: grid; grid-template-columns: 6.5rem minmax(0, 1fr); gap: 1rem; padding: .85rem 0; border-bottom: 1px solid #8885; align-items: start; }
    .delivery-heading { font-weight: bold; }
    .delivery-action button { display: block; min-height: 2.75rem; width: 100%; padding: .5rem; border: 1px solid currentColor; border-radius: .35rem; font-weight: bold; }
    .delivery-detail { overflow-wrap: anywhere; }
    .delivery-detail .error { margin: .35rem 0 0; }
    @media (max-width: 480px) { .delivery-row { grid-template-columns: 5.5rem minmax(0, 1fr); gap: .6rem; } }
  `],
})
export class Channels implements OnInit {
  readonly retrying = signal<number[]>([]);
  async checkBot(): Promise<void> {
    try {
      await this.api.send('POST', '/api/v1/admin/bot/check', {}, 'Done');
      await this.ngOnInit();
    } catch (e) { this.error.set(problem(e)); }
  }
  private readonly api = inject(Api);
  readonly mail = signal<MailView | null>(null);
  readonly bot = signal<BotView | null>(null);
  readonly publish = signal<PublishView | null>(null);
  readonly relay = signal<RelayView | null>(null);
  readonly relayUrl = signal('');
  readonly relayBox = signal('party');
  readonly relayKey = signal('');
  readonly relayPoll = signal(30);
  readonly providers = signal<Provider[]>([]);
  readonly jobs = signal<JobView[]>([]);
  readonly dropped = signal(0);
  readonly inbox = signal<InboxEntry[]>([]);
  readonly mailKey = signal('');
  readonly mailName = signal('party');
  readonly botTrust = signal('');
  readonly providerName = signal('');
  readonly mailFrom = signal('');
  readonly botInstance = signal('mastodon.social');
  readonly botToken = signal('');
  readonly botCommands = signal(true);
  readonly botPoll = signal(60);
  readonly providerBase = signal('');
  readonly providerTrust = signal('public');
  readonly repo = signal('');
  readonly branch = signal('main');
  readonly ghToken = signal('');
  readonly site = signal('');
  readonly every = signal(10);
  readonly error = signal('');
  readonly day = day;
  readonly v = value;

  async ngOnInit(): Promise<void> {
    await this.load();
    const mail = this.mail();
    if (mail && mail.state !== 'off') { this.mailFrom.set(mail.sender_email); this.mailName.set(mail.sender_name); }
    const b = this.bot();
    if (b && b.state !== 'off') {
      this.botInstance.set(b.instance);
      this.botCommands.set(b.commands);
      this.botPoll.set(b.poll_secs);
    }
    const p = this.publish();
    if (p && p.state !== 'off') {
      this.repo.set(p.repo);
      this.branch.set(p.branch);
      this.site.set(p.site_url);
      this.every.set(p.every_minutes);
    }
    const r = this.relay();
    if (r && r.state !== 'off') {
      this.relayUrl.set(r.url);
      this.relayBox.set(r.box_name);
      this.relayPoll.set(r.poll_secs);
    }
  }

  private async load(): Promise<void> {
    try {
      const [mail, bot, publish, providers, delivery, inbox, relay] = await Promise.all([
        this.api.get<MailView>('/api/v1/admin/mail', 'MailView'),
        this.api.get<BotView>('/api/v1/admin/bot', 'BotView'),
        this.api.get<PublishView>('/api/v1/admin/publish', 'PublishView'),
        this.api.get<{ providers: Provider[] }>('/api/v1/admin/providers', 'ProviderList'),
        this.api.get<{ jobs: JobView[]; dropped: number }>('/api/v1/admin/delivery', 'Delivery'),
        this.api.get<{ entries: InboxEntry[] }>('/api/v1/admin/inbox', 'InboxLog'),
        this.api.get<RelayView>('/api/v1/admin/relay', 'RelayView'),
      ]);
      this.relay.set(relay);
      this.mail.set(mail);
      this.bot.set(bot);
      this.publish.set(publish);
      this.providers.set(providers.providers);
      this.jobs.set(delivery.jobs);
      this.dropped.set(delivery.dropped);
      this.inbox.set(inbox.entries);
    } catch (e) {
      this.error.set(problem(e));
    }
  }

  private async act(f: () => Promise<unknown>): Promise<void> {
    this.error.set('');
    try {
      await f();
      await this.load();
      // The board checks keys on its worker: look again shortly.
      setTimeout(() => void this.load(), 3000);
    } catch (e) {
      this.error.set(problem(e));
    }
  }

  saveMail(e: Event): Promise<void> {
    e.preventDefault();
    return this.act(() => this.api.send('PUT', '/api/v1/admin/mail', { api_key: this.mailKey(), sender_email: this.mailFrom(), sender_name: this.mailName() }, 'MailView'));
  }

  saveBot(e: Event): Promise<void> {
    e.preventDefault();
    if (!['public', 'household'].includes(this.botTrust())) { this.error.set('Choose the bot certificate trust before saving.'); return Promise.resolve(); }
    const body = { instance: this.botInstance(), token: this.botToken(), trust: this.botTrust(), commands: this.botCommands(), poll_secs: this.botPoll() };
    return this.act(() => this.api.send('PUT', '/api/v1/admin/bot', body, 'BotView'));
  }

  savePublish(e: Event): Promise<void> {
    e.preventDefault();
    const body = { repo: this.repo(), branch: this.branch(), token: this.ghToken(), site_url: this.site(), every_minutes: this.every() };
    return this.act(() => this.api.send('PUT', '/api/v1/admin/publish', body, 'PublishView'));
  }

  saveRelay(e: Event): Promise<void> {
    e.preventDefault();
    const body = { url: this.relayUrl(), box_name: this.relayBox(), key: this.relayKey(), poll_secs: this.relayPoll() };
    return this.act(() => this.api.send('PUT', '/api/v1/admin/relay', body, 'RelayView'));
  }

  publishNow(): Promise<void> {
    return this.act(() => this.api.send('POST', '/api/v1/admin/publish/now', undefined, 'PublishView'));
  }

  addProvider(e: Event): Promise<void> {
    e.preventDefault();
    return this.act(() => this.api.send('POST', '/api/v1/admin/providers', { name: this.providerName(), base: this.providerBase(), trust: this.providerTrust() }, 'ProviderList'));
  }

  deleteProvider(id: number): Promise<void> {
    return this.act(() => this.api.send('DELETE', `/api/v1/admin/providers/${id}`, undefined, 'Done'));
  }

  remove(what: 'mail' | 'bot' | 'publish' | 'relay'): Promise<void> {
    if (!confirm(`Turn ${what} off? Its settings are forgotten.`)) return Promise.resolve();
    return this.act(() => this.api.send('DELETE', `/api/v1/admin/${what}`, undefined, 'Done'));
  }

  async retry(id: number): Promise<void> {
    if (this.retrying().includes(id)) return;
    this.retrying.update(ids => [...ids, id]);
    try { await this.act(() => this.api.send('POST', `/api/v1/admin/delivery/${id}/retry`, undefined, 'Done')); }
    finally { this.retrying.update(ids => ids.filter(value => value !== id)); }
  }
}
