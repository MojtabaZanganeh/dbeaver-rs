// CI-only exercise of the actual Tauri executable in its own disposable WebView2 profile.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';

const require = createRequire(new URL('../design/package.json', import.meta.url));
const { chromium, expect } = require('@playwright/test');
assert.equal(process.env.GITHUB_ACTIONS, 'true', 'Run this check on a hosted Actions runner.');
for (const key of ['CI_PG_BIN', 'CI_PG_HOST', 'CI_PG_PORT', 'CI_PG_DATABASE', 'CI_PG_USER', 'CI_PG_PASSWORD']) {
  assert.ok(process.env[key], 'The disposable PostgreSQL fixture must set ' + key + '.');
}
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
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('DOM.enable');
  await cdp.send('CSS.enable');
  const renderedFonts = [];
  const expectPersianFont = async (selector, source) => {
    await expect(page.locator(selector).first()).toBeVisible();
    await page.evaluate(async () => {
      await document.fonts.load('13px Vazirmatn', 'شناسه سفارش');
      await document.fonts.ready;
    });
    const { root } = await cdp.send('DOM.getDocument');
    const { nodeId } = await cdp.send('DOM.querySelector', { nodeId: root.nodeId, selector });
    assert.ok(nodeId, 'The mixed Persian identifier must exist in the rendered document.');
    let fonts;
    // Computed font-family and FontFaceSet only prove availability. CDP reports
    // the fonts that supplied actual glyphs for this visible identifier.
    try {
      await expect.poll(async () => {
        ({ fonts } = await cdp.send('CSS.getPlatformFontsForNode', { nodeId }));
        return fonts.some(font => font.familyName === 'Vazirmatn' && font.isCustomFont && font.glyphCount > 0);
      }, { message: 'Vazirmatn must supply rendered Persian identifier glyphs.' }).toBe(true);
    } finally {
      renderedFonts.push({
        source, selector,
        language: await page.locator('html').getAttribute('lang'),
        theme: await page.locator('html').getAttribute('data-theme'),
        fonts,
      });
      await writeFile(join(screenshots, 'rendered-fonts.json'), JSON.stringify(renderedFonts, null, 2) + '\n');
    }
  };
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
    await expect(run).not.toHaveClass(/\bcancel\b/);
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
    await expectPersianFont('#structure-content tbody th bdi', 'sqlite-column');
    await expectPersianFont('#structure-title bdi', 'sqlite-title');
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

  // Keep the SQLite checks above intact, then switch through the actual desktop
  // dialog to a separate, disposable PostgreSQL server created by this CI job.
  if (await html.getAttribute('lang') !== 'en') await page.locator('#language').click();
  if (await html.getAttribute('data-theme') !== 'dark') await page.locator('#theme').click();
  await page.locator('#database-actions').click();
  await page.locator('#open-postgres').click();
  await page.locator('#pg-host').fill(process.env.CI_PG_HOST);
  await page.locator('#pg-port').fill(process.env.CI_PG_PORT);
  await page.locator('#pg-database').fill(process.env.CI_PG_DATABASE);
  await page.locator('#pg-user').fill(process.env.CI_PG_USER);
  await page.locator('#pg-password').fill(process.env.CI_PG_PASSWORD);
  await page.locator('#pg-loopback').check();
  const discardPrompt = page.waitForEvent('dialog');
  await Promise.all([
    page.locator('#pg-connect').click(),
    (async () => {
      const dialog = await discardPrompt;
      assert.equal(dialog.type(), 'confirm');
      assert.equal(dialog.message(), 'Connecting will discard changes to the sample database. Continue?');
      await dialog.accept();
    })(),
  ]);
  await expect(page.locator('#postgres-dialog')).toBeHidden();
  await expect(page.locator('#pg-password')).toHaveValue('');
  await expect(page.locator('#connection-engine')).toHaveText('PostgreSQL');
  await expect(page.locator('#connection-mode')).toHaveAttribute('data-mode', 'readonly');
  await expect(page.locator('#transaction-state')).toBeHidden();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText(process.env.CI_PG_DATABASE);
  await expect(rows.first()).toContainText(process.env.CI_PG_USER);
  await expect(page.locator('#database-actions')).toBeEnabled();
  await page.locator('.table-name').getByText('ci_accounts', { exact: true }).click();
  await expect(editor).toHaveValue('SELECT *\nFROM "ci_accounts"\nLIMIT 100;');
  await expect(rows).toHaveCount(2);
  const exactAccount = rows.filter({ has: page.getByText('9223372036854775807', { exact: true }) });
  await expect(exactAccount.locator('td')).toHaveText([
    '9223372036854775807', 'تهران', '12345678901234567890123456789.123456789',
    'سلام 👋', 'NULL', 'Empty string', '00FF',
  ]);
  await expect(exactAccount.locator('.integer')).toHaveText('9223372036854775807');
  await expect(exactAccount.locator('.real')).toHaveText('12345678901234567890123456789.123456789');
  await expect(exactAccount.locator('.null')).toHaveText('NULL');
  await expect(exactAccount.locator('.blob')).toHaveText('00FF');
  const emptyAccount = rows.filter({ has: page.getByText('Synthetic account', { exact: true }) });
  await expect(emptyAccount.locator('.blob')).toHaveText('Empty blob');
  await expect(page.locator('.results [role=alert]')).toHaveCount(0);
  await page.screenshot({ path: join(screenshots, 'postgres-exact-preview.png'), animations: 'disabled' });

  for (const [language, theme] of [['fa', 'dark'], ['fa', 'light'], ['en', 'dark'], ['en', 'light']]) {
    if (await html.getAttribute('lang') !== language) await page.locator('#language').click();
    if (await html.getAttribute('data-theme') !== theme) await page.locator('#theme').click();
    await showStructure(mixedTable).click();
    await expect(structureContent.locator('tbody th').first()).toHaveText('شناسه id');
    await expect(structureContent.locator('tbody tr')).toHaveCount(5);
    await expect(structureContent).toContainText('numeric(38,9)');
    await expect(structureContent).toContainText("'یادداشت'::text");
    await expect(html).toHaveAttribute('lang', language);
    await expect(html).toHaveAttribute('dir', language === 'fa' ? 'rtl' : 'ltr');
    await expect(html).toHaveAttribute('data-theme', theme);
    await expect(structure.locator('#structure-title bdi')).toHaveCSS('direction', 'ltr');
    await expect(structureContent.locator('tbody th bdi').first()).toHaveCSS('direction', 'ltr');
    await expect(editor).toHaveCSS('direction', 'ltr');
    await expectPersianFont('#structure-content tbody th bdi', 'postgres-column');
    await expectPersianFont('#structure-title bdi', 'postgres-title');
    await page.screenshot({ path: join(screenshots, 'postgres-structure-' + language + '-' + theme + '.png'), animations: 'disabled' });
    await page.locator('#structure-close').click();
  }
  await showStructure(mixedTable).click();
  await page.locator('#structure-indexes').click();
  const expressionIndex = structureContent.locator('article').filter({
    has: page.getByText('ci_orders_note_idx', { exact: true }),
  });
  await expect(expressionIndex.locator('ol li')).toHaveCount(1);
  await expect(expressionIndex.locator('ol li')).toContainText('Expression');
  await expect(expressionIndex.locator('ol li')).toContainText('DESC');
  await expect(expressionIndex.locator('.structure-index-title')).toContainText('Partial');
  await expressionIndex.locator('summary').click();
  await expect(expressionIndex.locator('pre')).toContainText('lower("توضیح note") DESC');
  await expect(expressionIndex.locator('pre')).toContainText('INCLUDE (region)');
  await expect(expressionIndex.locator('pre')).toContainText(/WHERE.*amount/);
  await page.screenshot({ path: join(screenshots, 'postgres-expression-index.png'), animations: 'disabled' });
  await page.locator('#structure-keys').click();
  const foreignKeys = structureContent.locator('tbody tr');
  await expect(foreignKeys).toHaveCount(2);
  await expect(foreignKeys.nth(0).locator('td')).toHaveText([
    'account_id', 'public.ci_accounts (account_id)', 'CASCADE', 'RESTRICT',
  ]);
  await expect(foreignKeys.nth(1).locator('td')).toHaveText([
    'region', 'public.ci_accounts (region)', 'CASCADE', 'RESTRICT',
  ]);
  const keyPositions = await foreignKeys.locator('th').allTextContents();
  assert.match(keyPositions[0], /^\d+ \/ 1$/);
  assert.equal(keyPositions[1], keyPositions[0].replace(/1$/, '2'));
  await page.screenshot({ path: join(screenshots, 'postgres-composite-foreign-key.png'), animations: 'disabled' });
  await page.locator('#structure-ddl').click();
  await expect(structureContent).toHaveText('No SQL definition available');
  await page.locator('#structure-close').click();

  // The selector sends exact schema identifiers to every fresh native connection.
  const selectedSchema = 'شما "A,B"';
  const schemaSelect = page.locator('#schema-select');
  await expect(schemaSelect).toBeVisible();
  await expect(schemaSelect).toHaveValue('');
  await expect(schemaSelect.locator('option')).toHaveText([
    'Default search path (public)', 'ci_schema_revoked', 'public', selectedSchema,
  ]);
  await expect(schemaSelect).toHaveCSS('direction', 'ltr');
  await expect(page.locator('#schema-truncated')).toBeHidden();
  const schemaDraft = await editor.inputValue();
  await schemaSelect.selectOption(selectedSchema);
  await expect(schemaSelect).toBeEnabled();
  await expect(schemaSelect).toHaveValue(selectedSchema);
  await expect(editor).toHaveValue(schemaDraft);
  await expect(rows).toHaveCount(0);
  await expect(page.locator('.table-name bdi')).toHaveText(['ci_accounts']);
  await page.locator('.table-name').getByText('ci_accounts', { exact: true }).click();
  await expect(rows.locator('td')).toHaveText(['دادهٔ شمای دوم', '42']);
  await query('SELECT current_schema()::text, "نام schema", amount FROM ci_accounts');
  await expect(rows.locator('td')).toHaveText([selectedSchema, 'دادهٔ شمای دوم', '42']);
  for (const [language, theme] of [['fa', 'dark'], ['fa', 'light'], ['en', 'dark'], ['en', 'light']]) {
    if (await html.getAttribute('lang') !== language) await page.locator('#language').click();
    if (await html.getAttribute('data-theme') !== theme) await page.locator('#theme').click();
    await expect(schemaSelect).toHaveValue(selectedSchema);
    await expect(schemaSelect).toHaveCSS('direction', 'ltr');
    await expectPersianFont('#schema-select', 'postgres-schema');
    await page.screenshot({ path: join(screenshots, 'postgres-schema-' + language + '-' + theme + '.png'), animations: 'disabled' });
  }
  await showStructure('ci_accounts').click();
  await expect(structureContent.locator('tbody th')).toHaveText(['نام schema', 'amount']);
  await page.locator('#structure-close').click();
  // Change real server privileges after discovery, then try the stale candidate.
  // A failed switch must retain the committed selection, tables, SQL and result.
  const fixtureAdmin = sql => {
    assert.equal(process.env.CI_PG_HOST, '127.0.0.1');
    assert.equal(process.env.CI_PG_DATABASE, 'workbench_ci');
    return execFileSync(join(process.env.CI_PG_BIN, 'psql.exe'), [
      '--no-psqlrc', '--no-password', '--set', 'ON_ERROR_STOP=1', '--file', '-',
    ], {
      // Windows psql converts Unicode command-line arguments through its ANSI
      // code page. UTF-8 stdin keeps Persian fixture identifiers exact.
      input: sql + '\n', encoding: 'utf8', windowsHide: true, timeout: 5000,
      env: { ...process.env, PGHOST: process.env.CI_PG_HOST, PGPORT: process.env.CI_PG_PORT,
        PGDATABASE: process.env.CI_PG_DATABASE, PGUSER: 'ci_admin',
        PGPASSWORD: 'disposable_admin_ci_only', PGCLIENTENCODING: 'UTF8', PGCONNECT_TIMEOUT: '2',
        PGOPTIONS: '-c statement_timeout=2000' },
    });
  };
  const failedSwitchDraft = await editor.inputValue();
  fixtureAdmin('REVOKE USAGE ON SCHEMA ci_schema_revoked FROM ci_reader');
  await schemaSelect.selectOption('ci_schema_revoked');
  await expect(page.locator('.alert')).toContainText('USAGE permission is missing');
  await expect(schemaSelect).toBeEnabled();
  await expect(schemaSelect).toHaveValue(selectedSchema);
  await expect(editor).toHaveValue(failedSwitchDraft);
  await expect(rows.locator('td')).toHaveText([selectedSchema, 'دادهٔ شمای دوم', '42']);
  await expect(page.locator('.table-name bdi')).toHaveText(['ci_accounts']);
  // Dropping the currently selected schema must fail execution, never silently
  // execute the identically named public table. Default remains an explicit choice.
  fixtureAdmin('DROP SCHEMA "شما ""A,B""" CASCADE');
  await editor.fill('SELECT * FROM ci_accounts');
  await run.click();
  await expect(page.locator('.results [role=alert]')).toContainText('USAGE permission is missing');
  await expect(schemaSelect).toBeEnabled();
  await expect(schemaSelect).toHaveValue(selectedSchema);
  await expect(rows).toHaveCount(0);
  await page.locator('.navigator .section-title button').click();
  await expect(schemaSelect).toBeEnabled();
  await expect(schemaSelect).toHaveValue(selectedSchema);
  await expect(schemaSelect.locator('option')).toHaveText([
    'Default search path (public)', selectedSchema, 'public',
  ]);
  await expect(page.locator('.table-name bdi')).toHaveText(['ci_accounts']);
  await expect(page.locator('.alert')).toContainText('USAGE permission is missing');
  await schemaSelect.selectOption('');
  await expect(schemaSelect).toBeEnabled();
  await expect(schemaSelect).toHaveValue('');
  await expect(editor).toHaveValue('SELECT * FROM ci_accounts');
  await expect(rows).toHaveCount(0);
  await query('SELECT current_schema()::text');
  await expect(rows.locator('td')).toHaveText('public');
  await page.locator('.table-name').getByText('ci_accounts', { exact: true }).click();
  await expect(rows).toHaveCount(2);

  await query('SELECT last_value, is_called::int AS calls FROM ci_sequence');
  await expect(rows.locator('.integer')).toHaveText(['1', '0']);
  await editor.fill("SELECT nextval('ci_sequence')");
  await run.click();
  await expect(page.locator('.results [role=alert]')).toContainText('PostgreSQL 25006:');
  await expect(page.locator('.results [role=alert]')).toContainText(/nextval.*read-only transaction/);
  await expect(run).toBeEnabled();
  await query('SELECT last_value, is_called::int AS calls FROM ci_sequence');
  await expect(rows.locator('.integer')).toHaveText(['1', '0']);

  await editor.fill('SELECT pg_sleep(20)');
  await run.click();
  await expect(run).toHaveClass(/\bcancel\b/);
  await expect(page.locator('.results')).toHaveAttribute('aria-busy', 'true');
  await expect(schemaSelect).toBeDisabled();
  // Observe the real server wait before clicking Cancel so cancellation cannot
  // pass by only interrupting a queued frontend task or the connection setup.
  const serverSleeping = () => execFileSync(join(process.env.CI_PG_BIN, 'psql.exe'), [
    '--no-psqlrc', '--no-password', '--no-align', '--tuples-only', '--set', 'ON_ERROR_STOP=1',
    '--command', "SELECT count(*) FROM pg_catalog.pg_stat_activity WHERE usename = current_user AND datname = current_database() AND state = 'active' AND wait_event = 'PgSleep'",
  ], {
    encoding: 'utf8', windowsHide: true, timeout: 5000,
    env: {
      ...process.env,
      PGHOST: process.env.CI_PG_HOST, PGPORT: process.env.CI_PG_PORT,
      PGDATABASE: process.env.CI_PG_DATABASE, PGUSER: process.env.CI_PG_USER,
      PGPASSWORD: process.env.CI_PG_PASSWORD, PGCONNECT_TIMEOUT: '2',
      PGOPTIONS: '-c statement_timeout=2000',
    },
  }).trim();
  await expect.poll(serverSleeping, { timeout: 10_000, message: 'The real PostgreSQL query must reach pg_sleep.' }).toBe('1');
  const cancellingAt = Date.now();
  await run.click();
  await expect(page.locator('.results [role=alert]')).toContainText(/cancelled/, { timeout: 8000 });
  assert.ok(Date.now() - cancellingAt < 8000, 'Cancel must finish before pg_sleep or the server deadline.');
  await expect(run).not.toHaveClass(/\bcancel\b/);
  await expect(run).toBeEnabled();
  await expect.poll(serverSleeping).toBe('0');
  await query('SELECT 42 AS recovered');
  await expect(rows.locator('.integer')).toHaveText('42');
  await expect(page.locator('#connection-engine')).toHaveText('PostgreSQL');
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
