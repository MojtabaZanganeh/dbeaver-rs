// CI-only exercise of the actual Tauri executable in its own disposable WebView2 profile.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';

const require = createRequire(new URL('../design/package.json', import.meta.url));
const { chromium, expect } = require('@playwright/test');
assert.equal(process.env.GITHUB_ACTIONS, 'true', 'Run this check on a hosted Actions runner.');
const exe = resolve(process.argv[2]);
const profile = await mkdtemp(join(process.env.RUNNER_TEMP, 'rs-webview-'));
const screenshots = resolve('desktop-screenshots');
await mkdir(screenshots, { recursive: true });

// Scope browser automation to this one executable, with no shared browser data.
const port = 9222;
const app = spawn(exe, [], {
  windowsHide: true,
  stdio: 'inherit',
  env: {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER: profile,
  },
});
await once(app, 'spawn');

let browser;
let page;
async function attach() {
  const endpoint = 'http://127.0.0.1:' + port;
  const deadline = Date.now() + 45_000;
  let websocket;
  while (Date.now() < deadline) {
    assert.equal(app.exitCode, null, 'The desktop exited before presenting its WebView2 window.');
    try {
      const response = await fetch(endpoint + '/json/version', { signal: AbortSignal.timeout(1000) });
      if (response.ok) {
        websocket = (await response.json()).webSocketDebuggerUrl;
        if (websocket) break;
      }
    } catch {
      // The WebView2 process is still starting.
    }
    await wait(300);
  }
  if (!websocket) {
    const diagnostics = 'Get-Process -Id ' + app.pid + ' | Select-Object Name,Responding,MainWindowTitle; ' +
      'Get-Process -Name msedgewebview2 -ErrorAction SilentlyContinue | Measure-Object | Select-Object Count';
    console.error(execFileSync('pwsh', ['-NoProfile', '-Command', diagnostics], { encoding: 'utf8' }));
  }
  assert.ok(websocket, 'WebView2 did not open its test endpoint within 45 seconds.');
  browser = await chromium.connectOverCDP(websocket, { timeout: 15_000 });
  for (let i = 0; i < 150; i++) {
    const candidate = browser.contexts().flatMap(context => context.pages())
      .find(p => /^https?:\/\/tauri\.localhost(?:\/|$)/.test(p.url()));
    if (candidate) return candidate;
    await wait(200);
  }
  throw new Error('The bundled Tauri page did not load.');
}

try {
  page = await attach();
  page.setDefaultTimeout(15_000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', msg => { if (msg.type() === 'error') console.error(msg.text()); });
  // Subscribe before reloading so a failed WASM startup is visible in the job log.
  await page.reload({ waitUntil: 'domcontentloaded' });
  const html = page.locator('html');
  const editor = page.locator('#sql-editor');
  const rows = page.locator('#result-grid tbody tr');
  const tabs = page.getByRole('tab');
  await expect(rows.first()).toContainText('Nima Karimi', { timeout: 30_000 });
  await expect(page.locator('.table-name').getByText('customers', { exact: true })).toBeAttached();
  assert.equal(await page.locator('#sql-highlights').textContent(), await editor.inputValue());
  await page.screenshot({ path: join(screenshots, 'initial-syntax.png'), animations: 'disabled' });
  const draft = '-- بررسی مشتریان 👋\n' + await editor.inputValue();
  await editor.fill(draft);
  for (const [language, theme] of [['en', 'dark'], ['fa', 'dark'], ['fa', 'light'], ['en', 'light']]) {
    if (await html.getAttribute('lang') !== language) await page.locator('#language').click();
    if (await html.getAttribute('data-theme') !== theme) await page.locator('#theme').click();
    await expect(html).toHaveAttribute('lang', language);
    await expect(html).toHaveAttribute('dir', language === 'fa' ? 'rtl' : 'ltr');
    await expect(html).toHaveAttribute('data-theme', theme);
    await expect(editor).toHaveCSS('direction', 'ltr');
    await expect(editor).toHaveValue(draft);
    await expect(rows.first()).toContainText('Nima Karimi');
    await page.screenshot({ path: join(screenshots, language + '-' + theme + '.png'), animations: 'disabled' });
  }
  assert.ok(await page.evaluate(async () => (await document.fonts.load('13px Vazirmatn', 'فارسی')).length));
  const structure = page.locator('#structure-dialog');
  const structureContent = page.locator('#structure-content');
  const showStructure = name => page.locator('.object').filter({
    has: page.locator('.table-name').getByText(name, { exact: true }),
  }).locator('.show-structure');
  await showStructure('customers').click();
  await expect(structure).toBeVisible();
  await expect(structureContent.locator('tbody th').first()).toContainText('id');
  await expect(structureContent).toContainText('INTEGER');
  await page.locator('#structure-columns').press('End');
  await expect(page.locator('#structure-ddl')).toBeFocused();
  await expect(page.locator('#structure-ddl')).toHaveAttribute('aria-selected', 'true');
  await expect(structureContent.locator('textarea')).toHaveValue(/CREATE TABLE customers/);
  await page.keyboard.press('Control+S');
  await expect(structure).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(structure).toBeHidden();
  await expect(showStructure('customers')).toBeFocused();
  await expect(editor).toHaveValue(draft);
  await showStructure('orders').click();
  await page.locator('#structure-keys').click();
  await expect(structureContent).toContainText('customers (id)');
  await page.screenshot({ path: join(screenshots, 'table-structure.png'), animations: 'disabled' });
  await page.locator('#structure-close').click();
  await showStructure('customer_summary').click();
  await page.locator('#structure-indexes').click();
  await expect(structureContent).toContainText('No indexes defined');
  await page.locator('#structure-ddl').click();
  await expect(structureContent.locator('textarea')).toHaveValue(/CREATE VIEW customer_summary/);
  await page.keyboard.press('Escape');
  await expect(structure).toBeHidden();
  const idHeader = page.locator('#result-grid thead th').nth(1);
  for (const [direction, id] of [['ascending', '1'], ['descending', '6'], ['none', '3']]) {
    await idHeader.getByRole('button').click();
    await expect(idHeader).toHaveAttribute('aria-sort', direction);
    await expect(rows.first().locator('.integer').first()).toHaveText(id);
  }
  await page.locator('#database-actions').click();
  await page.locator('#open-postgres').click();
  await expect(page.locator('#postgres-dialog')).toBeVisible();
  const local = page.locator('#pg-loopback');
  await expect(local).toBeDisabled();
  await page.locator('#pg-host').fill('127.0.0.1');
  await local.check();
  await page.locator('#pg-host').fill('db.example.com');
  await expect(local).not.toBeChecked();
  await expect(local).toBeDisabled();
  await page.screenshot({ path: join(screenshots, 'pg-connection.png'), animations: 'disabled' });
  const password = page.locator('#pg-password');
  await password.fill('temporary-test-value');
  await password.press('Escape');
  await expect(page.locator('#postgres-dialog')).toBeHidden();
  await expect(password).toHaveValue('');
  await expect(editor).toHaveValue(draft);
  await tabs.nth(1).click();
  await expect(editor).toHaveValue(/customer_summary/);
  await tabs.first().click();
  await expect(editor).toHaveValue(draft);
  await page.locator('#filter').fill('تهران');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('علی رضایی');

  await editor.fill('SELECT missing_column FROM customers');
  await page.locator('#run').click();
  await expect(page.locator('.results [role=alert]')).toContainText('missing_column');
  await expect(page.locator('#run')).toBeEnabled();
  await editor.fill("SELECT 9223372036854775807, 'سلام 👋', NULL, '', X'00FF';");
  await editor.press('Control+Enter');
  await expect(rows).toHaveCount(1);
  await expect(rows.locator('.integer')).toHaveText('9223372036854775807');
  await expect(rows.locator('.null')).toHaveText('NULL');
  await expect(rows.locator('.text').first()).toHaveText('سلام 👋');
  await expect(rows.locator('.text').last()).not.toHaveText('NULL');
  await expect(rows.locator('.blob')).toHaveText('00FF');
  const state = page.locator('#transaction-state');
  const run = page.locator('#run');
  const query = async sql => {
    await editor.fill(sql);
    await run.click();
    await expect(run).toBeEnabled();
    await expect(page.locator('.results [role=alert]')).toHaveCount(0);
  };
  await page.locator('#begin-transaction').click();
  await expect(state).toHaveAttribute('data-active', 'true');
  await expect(page.locator('#open-database')).toBeDisabled();
  await query('CREATE TABLE scratch (name TEXT)');
  await expect(page.locator('.table-name').getByText('scratch', { exact: true })).toBeVisible();
  const mixedTable = 'سفارش orders';
  await query('CREATE TABLE "سفارش orders" ("شناسه id" INTEGER PRIMARY KEY, "توضیح note" TEXT)');
  await showStructure(mixedTable).click();
  await expect(structureContent.locator('tbody th').first()).toContainText('شناسه id');
  for (const [language, theme] of [['fa', 'dark'], ['fa', 'light'], ['en', 'dark'], ['en', 'light']]) {
    // Switch before opening: a modal correctly keeps shell controls inert.
    await page.locator('#structure-close').click();
    if (await html.getAttribute('lang') !== language) await page.locator('#language').click();
    if (await html.getAttribute('data-theme') !== theme) await page.locator('#theme').click();
    await showStructure(mixedTable).click();
    await expect(structureContent.locator('tbody th').first()).toContainText('شناسه id');
    await expect(structure.locator('#structure-title bdi')).toHaveCSS('direction', 'ltr');
    await expect(structureContent.locator('tbody th bdi').first()).toHaveCSS('direction', 'ltr');
    await expect(editor).toHaveCSS('direction', 'ltr');
    await page.screenshot({ path: join(screenshots, 'structure-' + language + '-' + theme + '.png'), animations: 'disabled' });
  }
  await page.locator('#structure-close').click();
  await page.locator('#rollback-transaction').click();
  await expect(state).toHaveAttribute('data-active', 'false');
  await expect(page.locator('.table-name').getByText('scratch', { exact: true })).toHaveCount(0);
  await expect(page.locator('.table-name').getByText(mixedTable, { exact: true })).toHaveCount(0);
  await page.locator('#begin-transaction').click();
  await expect(state).toHaveAttribute('data-active', 'true');
  await query('CREATE TABLE saved (id INTEGER PRIMARY KEY)');
  await page.locator('#commit-transaction').click();
  await expect(state).toHaveAttribute('data-active', 'false');
  await query('SELECT COUNT(*) FROM saved');
  await expect(rows.locator('.integer')).toHaveText('0');
  await expect(page.locator('#open-database')).toBeEnabled();
  assert.deepEqual(errors, []);
} catch (error) {
  if (page) {
    await page.screenshot({ path: join(screenshots, 'failure.png'), timeout: 5000 }).catch(() => {});
    console.error((await page.locator('body').innerText({ timeout: 2500 }).catch(() => '')).slice(0, 2000));
  }
  throw error;
} finally {
  if (browser) await browser.close().catch(() => {});
  if (app.exitCode === null) app.kill();
}
