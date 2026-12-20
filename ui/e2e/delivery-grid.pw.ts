import { test, expect } from '@playwright/test';
for (const width of [1280, 390]) test(`delivery actions stay in a left column at ${width}px`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await page.goto('/clubhouse/');
  // Phone layout uses different navigation; force the desktop/admin frame for this test.
  await page.evaluate(() => localStorage.setItem('party-clubhouse:view', 'desk'));
  await page.goto('/clubhouse/');
  await expect(page.locator('a[href="/clubhouse/admin"]').first()).toBeVisible();
  await page.evaluate(() => {
    const original = window.fetch; let retried = false;
    (window as any).retryCount = 0;
    window.fetch = async (input, init) => {
      const path = new URL(String(input), location.href).pathname;
      const json = (data: unknown) => new Response(JSON.stringify(data), { headers: { 'Content-Type': 'application/json', 'X-Wire-Format': 'json' } });
      if (path.includes('/admin/delivery/1/retry')) {
        (window as any).retryCount++; await new Promise(r => setTimeout(r, 700)); retried = true; return json({ ok: true });
      }
      if (path.endsWith('/admin/delivery')) return json({ jobs: [
        { id: 1, kind: 'public', state: retried ? 'queued' : 'failed', to: '', subject: 'Board activity', error: retried ? '' : 'Validation failed: Text character limit of 140 exceeded. A long explanation should wrap in the details column.', created: 1793450000, attempts: 3, next_at: 0 },
        { id: 2, kind: 'dm', state: 'failed', to: '@person@example.local', subject: 'Invitation notification with a longer subject', error: 'HTTP 503', created: 1793450000, attempts: 3, next_at: 0 },
      ], dropped: 0 });
      return original(input, init);
    };
  });
  await page.locator('a[href="/clubhouse/admin"]').first().click();
  await page.getByRole('link', { name: 'Email, bot and companion site' }).click();
  const table = page.getByRole('table', { name: 'Delivery queue' });
  await table.scrollIntoViewIfNeeded();
  const first = page.getByRole('button', { name: 'Retry delivery 1', exact: true });
  const second = page.getByRole('button', { name: 'Retry delivery 2', exact: true });
  await expect(first).toBeVisible(); await expect(second).toBeVisible();
  const a = await first.boundingBox(); const b = await second.boundingBox();
  expect(Math.abs(a!.x - b!.x)).toBeLessThan(1);
  const details = await table.locator('.delivery-detail').first().boundingBox();
  expect(a!.x + a!.width).toBeLessThan(details!.x);
  await table.screenshot({ path: test.info().outputPath(`delivery-${width}.png`) });
  await first.evaluate((button: HTMLButtonElement) => { button.click(); button.click(); });
  await expect(first).toBeDisabled();
  await expect(first).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).retryCount)).toBe(1);
});
