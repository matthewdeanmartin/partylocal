import { Component, inject, input, signal } from '@angular/core';
import { Api, problem } from './api';

export interface ReminderResult {
  recipients: number; queued: number; skipped: number; dropped: number; available_at: number;
}

@Component({
  selector: 'party-reminders',
  template: `
    <section aria-label="Send reminders">
      <button type="button" [disabled]="busy()" (click)="preview()">Send reminders now</button>
      @if (previewResult(); as p) {
        <p>{{ p.recipients }} invited people or respondents who haven't declined. Each person's notification preferences apply.</p>
        <button type="button" [disabled]="busy() || !p.recipients" (click)="send()">Queue reminders for {{ p.recipients }} people</button>
        <button type="button" [disabled]="busy()" (click)="previewResult.set(null)">Cancel</button>
      }
      @if (busy()) { <p role="status">Working…</p> }
      @if (result(); as r) { <p role="status">Reminders recorded for {{ r.recipients }} people; {{ r.queued }} deliveries queued, {{ r.skipped }} people without a queued delivery, {{ r.dropped }} deliveries dropped. Queued messages have not necessarily been delivered.</p> }
      @if (error()) { <p role="alert">{{ error() }}</p> }
    </section>
  `,
})
export class Reminders {
  private readonly api = inject(Api);
  readonly event = input.required<number>();
  readonly busy = signal(false);
  readonly error = signal('');
  readonly previewResult = signal<ReminderResult | null>(null);
  readonly result = signal<ReminderResult | null>(null);

  async preview(): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true); this.error.set(''); this.result.set(null); this.previewResult.set(null);
    try {
      const p = await this.api.get<ReminderResult>(`/api/v1/events/${this.event()}/reminders`, 'ReminderResult');
      if (p.available_at > Date.now() / 1000) this.error.set('Reminders were just sent. Please wait five minutes before sending again.');
      else this.previewResult.set(p);
    } catch (e) { this.error.set(problem(e)); }
    finally { this.busy.set(false); }
  }

  async send(): Promise<void> {
    if (this.busy() || !this.previewResult()) return;
    this.busy.set(true); this.error.set('');
    try {
      this.result.set(await this.api.send<ReminderResult>('POST', `/api/v1/events/${this.event()}/reminders`, {}, 'ReminderResult'));
      this.previewResult.set(null);
    } catch (e) { this.error.set(problem(e)); }
    finally { this.busy.set(false); }
  }
}
