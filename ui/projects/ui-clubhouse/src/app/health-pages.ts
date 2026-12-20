import { Component, inject } from '@angular/core';
import { RouterLink } from '@angular/router';
import { Api } from 'party-ng';
import { BoardHealth } from './health';

@Component({
  selector: 'party-service-status', imports: [RouterLink],
  template: `<main><h1>Service status</h1>
    <p>Notifications can fail even while the board’s pages work.</p>
    @if (state.error()) { <p role="alert">{{ state.error() }} Last successful check: {{ state.checked() || 'none' }}. The details below may be out of date.</p> }
    @if (!state.health() && state.busy()) { <p role="status">Checking the board…</p> }
    @if (state.health(); as health) {
      <h2>{{ health.status === 'ok' ? 'Services are healthy' : 'Services need attention' }}</h2>
      @for (check of health.checks; track check.id) {
        <section [class.failed]="check.status === 'fail'"><h3>{{ check.id }} — {{ check.status }}</h3><p>{{ check.summary }}</p>
          @if (check.id.startsWith('delivery.') || check.id.startsWith('bot.') || check.id.startsWith('publication.')) {
            <p>An administrator should inspect Channels for failed deliveries, saved credentials and pending work. Queueing a message does not confirm delivery.</p>
          }
        </section>
      }
      <p>Last successful check: {{ state.checked() }}</p>
    }
    <button type="button" (click)="state.refresh()" [disabled]="state.busy()">{{ state.busy() ? 'Checking…' : 'Check again' }}</button>
    @if (api.me()?.role === 'admin') { <p><a routerLink="/admin/channels">Open Channels diagnostics</a></p> }
    <p>If the board is unreachable, check power and home Wi-Fi. For certificate setup, <a href="http://party.local/trust">open the household trust page</a>.</p>
    <p><a routerLink="/">Back to Party</a></p>
  </main>`,
  styles: [`main { max-width: 52rem; margin: 2rem auto; padding: 1rem; font: 1rem/1.5 system-ui; } section { border-left: 4px solid #777; padding-left: 1rem; } section.failed { border-color: #b42030; }`],
})
export class ServiceStatus { readonly state = inject(BoardHealth); readonly api = inject(Api); }

@Component({
  selector: 'party-not-found', imports: [RouterLink],
  template: `<main style="padding:2rem"><h1>Page not found</h1><p>This link may be out of date. Check the address or return to Party.</p><a routerLink="/">Open Party</a> · <a routerLink="/service-status">Service status</a></main>`,
})
export class NotFound {}

@Component({
  selector: 'party-load-error', imports: [RouterLink],
  template: `<main style="padding:2rem"><h1>Could not open Party</h1><p>The board did not finish loading your session. Check its power and your home Wi-Fi, then try again.</p><button type="button" (click)="retry()">Try again</button> <a routerLink="/service-status">Service status</a></main>`,
})
export class LoadError { retry(): void { location.assign('/'); } }
