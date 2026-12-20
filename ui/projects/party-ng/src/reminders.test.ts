import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext } from '@angular/core';
import { expect, it, vi } from 'vitest';
import { Api } from './api';
import { Reminders } from './reminders';

it('previews before sending, blocks duplicate clicks, and reports a queued result', async () => {
  let finish!: (value: unknown) => void;
  const get = vi.fn().mockResolvedValue({ recipients: 3, available_at: 0 });
  const send = vi.fn(() => new Promise(resolve => { finish = resolve; }));
  const injector = createEnvironmentInjector([{ provide: Api, useValue: { get, send } }], null as unknown as EnvironmentInjector);
  try {
    const panel = runInInjectionContext(injector, () => new Reminders());
    Object.defineProperty(panel, 'event', { value: () => 9 });
    await panel.send(); expect(send).not.toHaveBeenCalled();
    await panel.preview(); expect(panel.previewResult()?.recipients).toBe(3);
    const pending = panel.send(); await panel.send();
    expect(send).toHaveBeenCalledTimes(1);
    finish({ recipients: 3, queued: 2, skipped: 1, dropped: 0, available_at: 123 });
    await pending;
    expect(panel.result()?.queued).toBe(2);
    expect(panel.previewResult()).toBeNull();
    expect(panel.busy()).toBe(false);
    get.mockRejectedValue(new TypeError('offline'));
    await panel.preview();
    expect(panel.error()).toContain('not responding');
    expect(panel.result()).toBeNull();
  } finally { injector.destroy(); }
});
