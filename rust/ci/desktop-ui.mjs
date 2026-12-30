// CI-only exercise of the actual Tauri executable in its own disposable WebView2 profile.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { createServer } from 'node:net';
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
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const { port } = listener.address();
listener.close();
await once(listener, 'close');
const app = spawn(exe, [], {
  windowsHide: true,
  stdio: 'inherit',
  env: {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=' + port,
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
