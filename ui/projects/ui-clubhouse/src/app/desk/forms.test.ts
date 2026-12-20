import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext } from '@angular/core';
import { Router } from '@angular/router';
import { describe, expect, it, vi } from 'vitest';
import { Api } from 'party-ng';
import { Theme } from '../theme';
import { NewEvent } from './forms';

describe('Club House event submission', () => {
  it('preserves a complete draft after a network failure and prevents simultaneous submissions', async () => {
    let reject!: (error: Error) => void;
    const send = vi.fn().mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }))
      .mockResolvedValue({ event: { id: 5 } });
    const navigate = vi.fn().mockResolvedValue(true);
    const injector = createEnvironmentInjector([
      { provide: Api, useValue: { send } }, { provide: Theme, useValue: {} },
      { provide: Router, useValue: { navigate } },
    ], null as unknown as EnvironmentInjector);
    const form = runInInjectionContext(injector, () => new NewEvent());
    form.group.set(2);
    form.set({ title: 'Crafting', about: 'Bring materials', where_kind: 'place', place: 'Our house' });
    const draft = structuredClone(form.draft());
    const event = { preventDefault() {} } as Event;
    const first = form.send(event);
    await form.send(event);
    expect(send).toHaveBeenCalledTimes(1);
    reject(new TypeError('Failed to fetch')); await first;
    expect(form.draft()).toEqual(draft); expect(form.group()).toBe(2);
    expect(form.busy()).toBe(false); expect(form.error()).toContain('not responding');
    expect(navigate).not.toHaveBeenCalled();
    await form.send(event);
    expect(send.mock.calls[1][2]).toEqual(send.mock.calls[0][2]);
    expect(navigate).toHaveBeenCalledWith(['/e', 5]);
    injector.destroy();
  });
});
