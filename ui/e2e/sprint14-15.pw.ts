import { test, expect } from '@playwright/test';

test('plans show loading and an error instead of claiming the list is empty', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.evaluate(() => {
    const original = window.fetch;
    window.fetch = async (input, init) => {
      if (String(input).includes('/api/v1/events')) {
        await new Promise(resolve => setTimeout(resolve, 1500));
        throw new TypeError('test offline');
      }
      return original(input, init);
    };
  });
  await page.locator('a[href="/clubhouse/plans"]').first().click();
  await expect(page.getByText('Loading plans…')).toBeVisible();
  await expect(page.getByText('No plans yet.', { exact: false })).not.toBeVisible();
  await expect(page.getByRole('alert')).toContainText('not responding');
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
});

test('signed-in users can see OAuth callback failures without being redirected away', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  await page.goto('/clubhouse/signin/finishing?failure=Provider%20declined%20the%20request');
  await expect(page.getByRole('alert')).toHaveText('Provider declined the request');
  await expect(page).toHaveURL(/signin\/finishing/);
});

test('host previews reminders and gets an honest queue result', async ({ page }) => {
  await page.goto('/clubhouse/');
  await expect(page.getByRole('radiogroup', { name: 'Theme' })).toBeVisible();
  const id = await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('party-demo:v1')!);
    return state.events.find((e: any) => e.hosts.includes(state.session) && e.status === 'scheduled').id;
  });
  await page.goto(`/clubhouse/e/${id}`);
  await page.getByRole('button', { name: 'Send reminders now', exact: true }).click();
  await expect(page.getByText("Each person's notification preferences apply.", { exact: false })).toBeVisible();
  await page.getByRole('button', { name: /^Queue reminders for/ }).click();
  await expect(page.getByRole('status')).toContainText('deliveries queued');
  await page.getByRole('button', { name: 'Send reminders now', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('wait five minutes');
});
