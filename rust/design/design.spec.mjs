import { test, expect } from '@playwright/test';

const conceptUrl = new URL('./index.html', import.meta.url).href;
const modes = [
  { language: 'en', direction: 'ltr', theme: 'dark' },
  { language: 'en', direction: 'ltr', theme: 'light' },
  { language: 'fa', direction: 'rtl', theme: 'dark' },
  { language: 'fa', direction: 'rtl', theme: 'light' },
];

for (const mode of modes) {
  test(mode.language + ' / ' + mode.theme + ': honest interactive HTML concept', async ({ page }, testInfo) => {
    const browserErrors = [];
    page.on('pageerror', error => browserErrors.push(error.message));
    page.on('console', message => {
      if (message.type() === 'error') browserErrors.push(message.text());
    });

    await page.goto(conceptUrl);
    const html = page.locator('html');
    const editor = page.locator('#input');
    await expect(editor).toBeVisible();
    await expect(page.locator('#rows tr')).toHaveCount(12);
    const originalSql = await editor.inputValue();
    expect(originalSql).toContain('SELECT');
    const revisedSql = "-- Editable design draft, not executed\nSELECT 'سلام / hello' AS greeting;\nSELECT 42 AS answer;";
    await editor.fill(revisedSql);

    if (await html.getAttribute('lang') !== mode.language) {
      await page.locator('#language').click();
    }
    if (await html.getAttribute('data-theme') !== mode.theme) {
      await page.locator('#theme').click();
    }
    await expect(html).toHaveAttribute('lang', mode.language);
    await expect(html).toHaveAttribute('dir', mode.direction);
    await expect(html).toHaveAttribute('data-theme', mode.theme);
    await expect(editor).toHaveValue(revisedSql);

    // A complete round trip for each switch must preserve the user's draft.
    for (const control of ['#theme', '#language']) {
      await page.locator(control).click();
      await expect(editor).toHaveValue(revisedSql);
      await page.locator(control).click();
      await expect(editor).toHaveValue(revisedSql);
    }
    await expect(html).toHaveAttribute('lang', mode.language);
    await expect(html).toHaveAttribute('dir', mode.direction);
    await expect(html).toHaveAttribute('data-theme', mode.theme);
    await expect(editor).toHaveAttribute('dir', 'ltr');
    await expect(editor).toHaveCSS('direction', 'ltr');
    await expect(page.locator('.editor')).toHaveCSS('direction', 'ltr');
    await expect(page.locator('#highlight')).toHaveCSS('direction', 'ltr');

    // Two editable tabs also keep distinct drafts across tab changes.
    await page.locator('.tab[data-tab="1"]').click();
    const secondSql = "-- Second draft stays separate\nSELECT 'دوم / second' AS draft;";
    await editor.fill(secondSql);
    await page.locator('.tab[data-tab="0"]').click();
    await expect(editor).toHaveValue(revisedSql);
    await page.locator('.tab[data-tab="1"]').click();
    await expect(editor).toHaveValue(secondSql);
    await page.locator('.tab[data-tab="0"]').click();

    await expect(page.locator('.banner')).toContainText('Design preview · sample data');
    await expect(page.locator('.banner')).toContainText('پیش‌نمایش طراحی');
    await expect(page.locator('.sampletag')).toHaveText(mode.language === 'fa' ? 'دادهٔ نمونه' : 'SAMPLE DATA');
    await expect(page.locator('.run')).toBeDisabled();
    await expect(page.locator('.run')).toHaveText(mode.language === 'fa' ? 'اجرای پرس‌وجو' : 'Run query');
    await expect(page.locator('#executionNote')).toContainText(mode.language === 'fa' ? 'غیرفعال' : 'disabled');
    await expect(page.locator('.statusbar .preview')).toContainText(mode.language === 'fa' ? 'بدون اتصال' : 'no database connected');

    // Local sample interactions do not pretend to execute a query.
    await page.locator('#filter').fill('Juniper');
    await expect(page.locator('#rows tr')).toHaveCount(1);
    await page.locator('#rows tr').click();
    await expect(page.locator('#customer')).toHaveText('Juniper Labs');
    await page.locator('#filter').fill('');
    await expect(page.locator('#rows tr')).toHaveCount(12);
    await expect(editor).toHaveValue(revisedSql);
    await expect(page.locator('.run')).toBeDisabled();

    // Restore the representative draft for reviewable screenshots, not baselines.
    await editor.fill(originalSql);
    await page.locator('#rows tr').first().click();
    await page.locator('#theme').focus();
    const screenshotPath = testInfo.outputPath(mode.language + '-' + mode.theme + '-design.png');
    await page.screenshot({ path: screenshotPath, fullPage: true, animations: 'disabled' });
    await testInfo.attach('HTML concept - ' + mode.language + ' - ' + mode.theme, {
      path: screenshotPath,
      contentType: 'image/png',
    });
    expect(browserErrors, 'The interactive concept emitted a browser runtime or console error.').toEqual([]);
  });
}
