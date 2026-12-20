import { HealthBanner } from './health';
import { Component, DestroyRef, inject, signal } from '@angular/core';
import { NavigationError, NavigationStart, Router, RouterOutlet } from '@angular/router';
import { View } from './view';

/**
 * Club House: the desktop forms app (under /) and the phone deck (under
 * /m), one board. A phone opening a desktop link is sent to the deck.
 */
@Component({
  selector: 'party-root',
  imports: [RouterOutlet, HealthBanner],
  template: `<party-health-banner />@if (navigationFailed()) { <section role="alert" style="padding:1rem"><h1>This page could not load</h1><p>Check your connection, then reload to try again.</p><button type="button" (click)="reload()">Reload page</button></section> }<router-outlet />`,
})
export class App {
  readonly navigationFailed = signal(false);
  reload(): void { location.reload(); }
  private readonly view = inject(View);
  private readonly router = inject(Router);

  constructor() {
    const errors = this.router.events.subscribe(e => {
      if (e instanceof NavigationError) { this.navigationFailed.set(true); console.warn('[party] page navigation failed'); }
      else if (e instanceof NavigationStart) this.navigationFailed.set(false);
    });
    inject(DestroyRef).onDestroy(() => errors.unsubscribe());
    const first = this.router.events.subscribe((e) => {
      if (!(e instanceof NavigationStart)) return;
      first.unsubscribe();
      const to = this.view.settle(e.url);
      if (to) setTimeout(() => void this.router.navigateByUrl(to, { replaceUrl: true }));
    });
  }
}
