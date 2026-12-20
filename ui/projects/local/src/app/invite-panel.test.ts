import '@angular/compiler';
import { createEnvironmentInjector, EnvironmentInjector, runInInjectionContext, signal } from '@angular/core';
import { describe, expect, it, vi } from 'vitest';
import { Api } from './api';
import { InvitePanel } from './invite-panel';

describe('existing-account invitations', () => {
  it.each(['event', 'group'] as const)('invites an existing person to a %s without creating another account', async kind => {
    const send = vi.fn().mockResolvedValue({});
    const get = vi.fn(async (path: string) => path.includes('/people?')
      ? { people: [{ id: 4, display_name: 'Matt' }], next: 0 } : { invites: [] });
    const injector = createEnvironmentInjector([{ provide: Api, useValue: { get, send } }], null as unknown as EnvironmentInjector);
    const panel = runInInjectionContext(injector, () => new InvitePanel());
    Object.defineProperty(panel, 'kind', { value: signal(kind) });
    Object.defineProperty(panel, 'target', { value: signal(5) });
    panel.query.set('Matt'); await panel.searchPeople({ preventDefault() {} } as Event);
    expect(panel.people()[0].id).toBe(4);
    send.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await panel.invitePerson(4);
    expect(panel.added()).toEqual([]); expect(panel.error()).toContain('not responding');
    await panel.invitePerson(4);
    expect(send).toHaveBeenLastCalledWith('POST', '/api/v1/invitations', expect.objectContaining({ target_kind: kind, target: 5, person: 4 }), 'InviteView');
    expect(panel.added()).toEqual([4]);
    await panel.invitePerson(4); expect(send).toHaveBeenCalledTimes(2);
    expect(send.mock.calls.every(call => call[1] !== '/api/v1/people')).toBe(true);
    injector.destroy();
  });
});
