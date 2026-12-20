import { Component, DestroyRef, Injectable, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';

export interface HealthCheck { id: string; status: string; summary: string; runbook?: string }
export interface Health { schema: string; status: string; checks: HealthCheck[] }

@Injectable({ providedIn: 'root' })
export class BoardHealth {
  readonly health = signal<Health | null>(null);
  readonly error = signal('');
  readonly busy = signal(false);
  readonly checked = signal('');
  readonly problems = computed(() => this.health()?.checks.filter(c => c.status !== 'ok') ?? []);
  readonly headline = computed(() => this.error() || (this.health()?.status === 'fail'
    ? 'Party needs attention. Some services are failing.'
    : this.health()?.status === 'warn' ? 'Party has service warnings.' : ''));
  constructor() {
    void this.refresh();
    const timer = setInterval(() => { if (document.visibilityState === 'visible') void this.refresh(); }, 60_000);
    const visible = () => { if (document.visibilityState === 'visible') void this.refresh(); };
    document.addEventListener('visibilitychange', visible);
    inject(DestroyRef).onDestroy(() => { clearInterval(timer); document.removeEventListener('visibilitychange', visible); });
  }
  async refresh(): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    try {
      const response = await fetch('/.well-known/ops/health', { headers: { Accept: 'application/json' }, cache: 'no-store', signal: AbortSignal.timeout(15_000) });
      if (!response.ok) throw new Error('health response');
      const health: Health = await response.json();
      if (health.schema !== 'miniframework.health/1' || !['ok', 'warn', 'fail'].includes(health.status)
        || !Array.isArray(health.checks) || health.checks.some(c => typeof c.id !== 'string' || typeof c.summary !== 'string' || !['ok', 'warn', 'fail'].includes(c.status))) throw new Error('invalid health');
      this.health.set(health); this.error.set(''); this.checked.set(new Date().toLocaleTimeString());
    } catch {
      this.error.set('Cannot check Party’s services. Check the board’s power and your home Wi-Fi, then try again.');
      console.warn('[party] health check failed');
    } finally { this.busy.set(false); }
  }
}

@Component({
  selector: 'party-health-banner', imports: [RouterLink],
  template: `@if (state.headline()) { <aside role="alert"><strong>{{ state.headline() }}</strong> <a routerLink="/service-status">View service status</a></aside> }`,
  styles: [`aside { padding: .8rem 1rem; background: #8d1422; color: white; border-bottom: 3px solid #f5b6b6; font: 1rem/1.5 system-ui; } a { color: white; text-decoration: underline; margin-left: .5rem; }`],
})
export class HealthBanner { readonly state = inject(BoardHealth); }
