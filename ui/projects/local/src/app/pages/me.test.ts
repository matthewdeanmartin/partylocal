import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext } from '@angular/core';
import { Router } from '@angular/router';
import { expect, it, vi } from 'vitest';
import { Api } from '../api';
import { Profile } from './me';

it('blocks duplicate linking and surfaces failure beside the linking controls', async () => {
  let reject!: (error: Error) => void;
  const startMastodon = vi.fn(() => new Promise<void>((_, fail) => { reject = fail; }));
  const injector = createEnvironmentInjector([
    { provide: Api, useValue: { startMastodon } }, { provide: Router, useValue: {} },
  ], null as unknown as EnvironmentInjector);
  try {
    const page = runInInjectionContext(injector, () => new Profile());
    const pending = page.link(1);
    expect(page.linking()).toBe(true);
    await page.link(1);
    expect(startMastodon).toHaveBeenCalledTimes(1);
    reject(new Error('Instance unavailable'));
    await pending;
    expect(page.linking()).toBe(false);
    expect(page.linkError()).toContain('Instance unavailable');
  } finally { injector.destroy(); }
});
