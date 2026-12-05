import { expect, test } from '@playwright/test';

// Run against the candidate Vite server. Stop the application module at its
// entry so the assertion observes the pre-module document itself.
test('cached native theme is applied before the application module', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.addInitScript(() => {
    localStorage.setItem('soda.themeBoot.v1', JSON.stringify({ fixed: { vars: { '--soda-boot-test': 'old' } } }));
    localStorage.setItem('soda.native.themeBoot.v1', JSON.stringify({
      auto: true, uiStyle: 'modern', buttonTheme: 'actions',
      light: { vars: { '--soda-boot-test': 'light' }, colorScheme: 'light' },
      dark: { vars: { '--soda-boot-test': 'dark' }, colorScheme: 'dark' },
    }));
  });
  await page.route('**/main.ts', route => route.fulfill({ status: 200, contentType: 'text/javascript', body: '' }));
  await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute('data-ui-style', 'modern');
  await expect(page.locator('html')).toHaveAttribute('data-button-theme', 'actions');
  expect(await page.evaluate(() => ({ color: document.documentElement.style.getPropertyValue('--soda-boot-test'),
    scheme: document.documentElement.style.colorScheme }))).toEqual({ color: 'light', scheme: 'light' });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.reload();
  expect(await page.evaluate(() => document.documentElement.style.getPropertyValue('--soda-boot-test'))).toBe('dark');
});
