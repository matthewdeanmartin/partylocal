import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext } from '@angular/core';
import { afterEach, expect, it, vi } from 'vitest';
import { BoardHealth } from './health';
afterEach(() => vi.unstubAllGlobals());
it('keeps failures visible through a failed refresh, then clears on recovery', async () => {
  const fetch = vi.fn().mockResolvedValue({ ok: true, json: async () => ({ schema: 'miniframework.health/1', status: 'fail', checks: [{ id: 'delivery.mastodon', status: 'fail', summary: '3 failed' }] }) });
  vi.stubGlobal('fetch', fetch);
  vi.stubGlobal('document', { visibilityState: 'visible', addEventListener: vi.fn(), removeEventListener: vi.fn() });
  const injector = createEnvironmentInjector([], null as unknown as EnvironmentInjector);
  const health = runInInjectionContext(injector, () => new BoardHealth());
  try {
    await vi.waitFor(() => expect(health.busy()).toBe(false));
    expect(health.headline()).toContain('failing');
    fetch.mockRejectedValue(new TypeError('offline'));
    await health.refresh();
    expect(health.headline()).toContain('Cannot check');
    expect(health.problems()).toHaveLength(1);
    fetch.mockResolvedValue({ ok: true, json: async () => ({ schema: 'miniframework.health/1', status: 'ok', checks: [] }) });
    await health.refresh();
    expect(health.headline()).toBe('');
    expect(health.problems()).toEqual([]);
    fetch.mockResolvedValue({ ok: true, json: async () => ({ status: 'ok' }) });
    await health.refresh();
    expect(health.error()).not.toBe('');
  } finally { injector.destroy(); }
});

it('HTTP entry upgrades only the production hostname and preserves the complete deep link', async () => {
  const { readFileSync } = await import('node:fs');
  const { runInNewContext } = await import('node:vm');
  const html = readFileSync('projects/ui-clubhouse/src/index.html', 'utf8');
  const script = html.match(/<script>([\s\S]*?)<\/script>/)![1];
  const replace = vi.fn();
  for (const href of ['http://party.local/plans?view=mine#today', 'http://party.local/invite/example', 'http://localhost:4200/plans', 'https://party.local/plans']) {
    const url = new URL(href);
    runInNewContext(script, { URL, location: { protocol: url.protocol, hostname: url.hostname, port: url.port, href, replace } });
  }
  expect(replace.mock.calls).toEqual([['https://party.local/plans?view=mine#today'], ['https://party.local/invite/example']]);
});
