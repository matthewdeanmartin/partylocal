import { test, expect } from '@playwright/test';

test('a delivery failure raises a red flag, details survive offline, and recovery clears it', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const original = window.fetch;
    (window as any).healthMode = 'fail';
    window.fetch = async (input, init) => {
      if (String(input).includes('/.well-known/ops/health')) {
        const mode = (window as any).healthMode;
        if (mode === 'offline') throw new TypeError('offline');
        return new Response(JSON.stringify({ schema: 'miniframework.health/1', status: mode, checks: mode === 'fail' ? [{ id: 'delivery.mastodon', status: 'fail', summary: '3 failed deliveries' }] : [] }), { headers: { 'Content-Type': 'application/json' } });
      }
      return original(input, init);
    };
  });
  await page.locator('a[href="/clubhouse/service-status"]').first().click();
  await page.getByRole('button', { name: 'Check again' }).click();
  await expect(page.locator('party-health-banner')).toContainText('services are failing');
  await expect(page.getByText('3 failed deliveries', { exact: true })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('service-status.png'), fullPage: true });
  await page.evaluate(() => { (window as any).healthMode = 'offline'; });
  await page.getByRole('button', { name: 'Check again' }).click();
  await expect(page.getByText('The details below may be out of date.', { exact: false })).toBeVisible();
  await page.evaluate(() => { (window as any).healthMode = 'ok'; });
  await page.getByRole('button', { name: 'Check again' }).click();
  await expect(page.locator('party-health-banner')).toBeEmpty();
  await expect(page.getByRole('heading', { name: 'Services are healthy' })).toBeVisible();
});

test('desktop and phone notices separate event dates and preserve unread state', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    const event = state.events[0]; const now = Math.floor(Date.now() / 1000);
    const rows = [
      { id: 9001, title: 'Upcoming test', start: now + 3600, end: now + 7200, status: 'scheduled' },
      { id: 9002, title: 'Past test', start: now - 7200, end: now - 3600, status: 'scheduled' },
      { id: 9003, title: 'Cancelled test', start: now + 3600, end: now + 7200, status: 'cancelled' },
      { id: 9004, title: 'Undated test', start: 0, end: 0, status: 'scheduled' },
    ];
    state.events.push(...rows.map(row => ({ ...event, ...row })));
    state.notices = rows.map((row, i) => ({ id: 9001 + i, to: state.session, kind: 'changed', event: row.id, group: event.group, actor: 0, created: now, read: false, count: 1 }));
    localStorage.setItem('party-demo:v1', JSON.stringify(state));
  });
  for (const path of ['/clubhouse/notices', '/clubhouse/m/inbox']) {
    await page.evaluate(() => localStorage.removeItem('party-clubhouse:view'));
    if (path.includes('/m/')) await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(path);
    for (const name of ['Upcoming', 'Past', 'Cancelled', 'Other']) await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
    await expect(page.locator('.unread')).toHaveCount(4);
    await page.screenshot({ path: test.info().outputPath((path.includes('/m/') ? 'notices-mobile' : 'notices-desktop') + '.png'), fullPage: true });
  }
});

test('unknown links explain the missing page', async ({ page }) => {
  await page.goto('/clubhouse/not-a-real-page');
  await expect(page.getByRole('heading', { name: 'Page not found' })).toBeVisible();
});

test('a failed lazy page download gives a visible reload action', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.route('**/*.js', route => route.abort());
  await page.locator('a[href="/clubhouse/profile"]').first().click();
  await expect(page.getByRole('heading', { name: 'This page could not load' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reload page' })).toBeVisible();
});
