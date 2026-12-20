import { test, expect } from '@playwright/test';

test('two-day events stay inside each week column', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    const event = state.events.find((e: any) => e.hosts.includes(state.session));
    event.title = 'Two-day regression'; event.status = 'scheduled';
    event.start = new Date(2030, 0, 8, 21).getTime() / 1000;
    event.end = new Date(2030, 0, 10, 21).getTime() / 1000;
    localStorage.setItem('party-demo:v1', JSON.stringify(state));
  });
  await page.goto('/clubhouse/calendar?v=week&d=2030-01-08');
  const segments = page.locator('cal-week .block').filter({ hasText: 'Two-day regression' });
  await expect(segments).toHaveCount(3);
  for (const block of await segments.all()) {
    const bounds = await block.evaluate(element => {
      const event = element.getBoundingClientRect();
      const column = element.closest('.slots')!.getBoundingClientRect();
      return { top: event.top - column.top, bottom: event.bottom - column.bottom };
    });
    expect(bounds.top).toBeGreaterThanOrEqual(0);
    expect(bounds.bottom).toBeLessThanOrEqual(1);
  }
});

test('an empty legacy board gets a selected default household and can switch without losing the draft', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    state.households = [];
    localStorage.setItem('party-demo:v1', JSON.stringify(state));
  });
  await page.goto('/clubhouse/new');
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('Keep my crafting party');
  await page.getByRole('combobox', { name: 'Where', exact: true }).selectOption('home');
  const household = page.getByRole('combobox', { name: 'Household', exact: true });
  await expect(household.locator('option:checked')).toHaveText('My household');
  await expect(page.getByRole('link', { name: 'Admin → Households' })).toBeVisible();
  await page.getByRole('button', { name: 'Use a place instead' }).click();
  await expect(page.getByRole('textbox', { name: 'Place', exact: true })).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Title', exact: true })).toHaveValue('Keep my crafting party');
});

test('a signed-out phone opens an invitation directly without redirecting or redeeming it', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    const group = state.groups[0];
    state.session = 0;
    state.invites.push({ id: 999, token: 'phone-invite-regression', target_kind: 'group', target: group.id,
      issuer: state.people[0].id, email: '', handle: '', person: 0, expires: 4102444800, uses_left: 1, status: 'open' });
    localStorage.setItem('party-demo:v1', JSON.stringify(state));
    localStorage.removeItem('party-clubhouse:view');
  });
  await page.setViewportSize({ width: 393, height: 851 });
  await page.goto('/clubhouse/invite/phone-invite-regression');
  await expect(page.getByRole('heading', { name: "You're invited" })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Sign in', exact: true }).first()).toBeVisible();
  await expect(page).toHaveURL(/\/clubhouse\/invite\/phone-invite-regression$/);
  expect(await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    return { session: state.session, status: state.invites.find((i: any) => i.id === 999).status };
  })).toEqual({ session: 0, status: 'open' });
});
