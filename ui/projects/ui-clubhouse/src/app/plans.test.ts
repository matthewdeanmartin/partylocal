import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext } from '@angular/core';
import { expect, it, vi } from 'vitest';
import { Api } from 'party-ng';
import { Plans as DesktopPlans } from './desk/pages';
import { Plans as MobilePlans } from './mobile/pages';
import { Theme } from './theme';

it.each([DesktopPlans, MobilePlans])('%s distinguishes pending, failed and successful empty loads', async (Plans) => {
  let reject!: (error: Error) => void;
  const pending = new Promise((_, fail) => { reject = fail; });
  const get = vi.fn(() => pending);
  const injector = createEnvironmentInjector([
    { provide: Api, useValue: { get } }, { provide: Theme, useValue: {} },
  ], null as unknown as EnvironmentInjector);
  try {
    const page = runInInjectionContext(injector, () => new Plans());
    expect(page.loading()).toBe(true);
    const loading = page.ngOnInit();
    expect(page.loading()).toBe(true);
    reject(new TypeError('offline'));
    await loading;
    expect(page.loading()).toBe(false);
    expect(page.error()).toContain('not responding');
    get.mockImplementation(async () => ({ events: [], groups: [], next: 0 }));
    await page.ngOnInit();
    expect(page.loading()).toBe(false);
    expect(page.error()).toBe('');
    expect(page.plans()).toEqual([]);
  } finally { injector.destroy(); }
});
