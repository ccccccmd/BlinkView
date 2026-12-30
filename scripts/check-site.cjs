// Exercise the static Pages build at a non-root URL, with no external requests.
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const http = require('node:http');
const path = require('node:path');
const { chromium } = require(process.env.PWCORE || 'playwright-core');

const root = path.resolve(process.argv[2] || 'dist/site');
const prefix = '/BlinkView/';
const types = { '.svg': 'image/svg+xml', '.css': 'text/css', '.js': 'text/javascript',
  '.webp': 'image/webp', '.html': 'text/html; charset=utf-8' };
const faults = [];

const server = http.createServer(async (request, response) => {
  const url = new URL(request.url, 'http://localhost');
  const name = url.pathname.slice(prefix.length) || 'index.html';
  const file = path.resolve(root, name);
  try {
    if (!url.pathname.startsWith(prefix) || !file.startsWith(root + path.sep)) throw Error();
    const data = await fs.readFile(file);
    response.setHeader('Content-Type', types[path.extname(file)] || 'application/octet-stream');
    response.end(data);
  } catch {
    response.writeHead(404).end();
  }
});

async function verify(browser, lang, width, height) {
  const base = 'http://127.0.0.1:' + server.address().port;
  const zh = lang === 'zh-CN';
  const mobile = width <= 860;
  const reduced = width !== 1440 && width !== 390;
  const page = await browser.newPage({
    viewport: { width, height }, reducedMotion: reduced ? 'reduce' : 'no-preference', hasTouch: mobile,
  });
  page.setDefaultTimeout(6000);
  page.on('pageerror', err => faults.push(String(err)));
  page.on('response', response => {
    if (response.status() >= 400) faults.push(response.url());
  });
  await page.route('**/*', route => {
    if (new URL(route.request().url()).origin === base) return route.continue();
    faults.push(route.request().url());
    return route.abort();
  });
  await page.goto(base + prefix + (zh ? 'zh-CN/' : '') + 'index.html');
  const checkSize = async () => {
    const size = await page.evaluate(() => document.documentElement.scrollWidth);
    assert(size <= width, lang + ' ' + width + ' overflow ' + size);
  };
  await checkSize();
  assert.equal(await page.locator('html').getAttribute('lang'), lang);
  assert.equal(await page.locator('h1').count(), 1);
  const cta = await page.locator('.actions .btn--primary').boundingBox();
  assert(cta.y + cta.height <= height, 'Download must be visible at ' + width);
  assert.equal(await page.locator('#menu').isVisible(), mobile);
  if (mobile) {
    await page.locator('#menu').click();
    assert(await page.locator('#navigation').isVisible());
    await page.keyboard.press('Escape');
    assert(!await page.locator('#navigation').isVisible());
  }
  await page.locator('.thumbs button').first().focus();
  await page.keyboard.press('ArrowRight');
  await page.waitForSelector('.scene.tide:not([hidden])');
  await page.keyboard.press('ArrowRight');
  await page.waitForSelector('.scene.dune:not([hidden])');
  await page.locator('.next').click();
  await page.waitForSelector('.scene.alpine:not([hidden])');
  await page.locator('.thumbs button').nth(1).click();
  await page.locator('.thumbs button').last().click();
  await page.waitForFunction(() => document.querySelectorAll('.scene:not([hidden])').length === 1 &&
    !document.querySelector('.scene.dune').hidden);
  assert.equal(await page.locator('.thumbs [aria-pressed=true]').count(), 1);
  if (reduced) {
    assert.equal(await page.evaluate(() => document.getAnimations().filter(a => a.playState === 'running').length), 0);
  }
  const tabs = page.getByRole('tab');
  await tabs.first().focus();
  for (const [key, index] of [['ArrowRight', 1], ['w', 2], ['PageDown', 3], ['Home', 0]]) {
    await page.keyboard.press(key);
    await page.waitForSelector('#t' + index + '[aria-selected=true]');
    await page.waitForSelector('#s' + index + ':visible');
    assert.equal(await page.locator('[role=tabpanel]:visible').count(), 1);
  }
  await page.locator('#s0 a').click();
  await page.waitForSelector('dialog[open]');
  await page.locator('.magnify').press('Enter');
  await page.waitForSelector('.magnify[aria-pressed=true]');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');
  await page.waitForSelector('dialog[open]', { state: 'detached' });
  assert(await page.locator('#s0 a').evaluate(el => el === document.activeElement));
  const initial = await page.locator('.bar i').first().evaluate(el => el.style.width);
  for (const [index, reading] of [[1, '81.66'], [2, '9.42'], [0, '72.37']]) {
    await page.locator('[data-metric]').nth(index).click();
    assert.equal(await page.locator('.value').first().textContent(), reading);
    if (index === 1) {
      const full = await page.locator('.bar i').first().evaluate(el => el.style.width);
      assert(parseFloat(full) > parseFloat(initial), 'Both timing views must use one scale');
    }
  }
  for (const summary of await page.locator('summary').all()) await summary.click();
  await checkSize();
  const problems = await page.evaluate(async () => {
    await Promise.all([...document.images].map(img => {
      img.loading = 'eager';
      return img.decode().catch(() => {});
    }));
    return [
      ...[...document.images].filter(img => img.src && !img.naturalWidth).map(img => img.src),
      ...[...document.links].filter(a => a.hash && a.origin === location.origin &&
        !document.getElementById(a.hash.slice(1))).map(a => a.href),
    ];
  });
  assert.deepEqual(problems, []);
  assert.deepEqual(faults, []);
  if (width === 1440) {
    await page.locator('.locale').click();
    assert.equal(await page.locator('html').getAttribute('lang'), zh ? 'en' : 'zh-CN');
  }
  await page.close();
  console.log('Passed', lang, width, height, reduced ? 'reduced' : 'motion');
}

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  let browser;
  try {
    browser = await chromium.launch();
    for (const lang of ['en', 'zh-CN']) {
      for (const [w, h] of [[1440, 900], [1280, 720], [1024, 768], [820, 1180], [768, 1024],
        [390, 844], [320, 640]]) await verify(browser, lang, w, h);
    }
  } finally {
    if (browser) await browser.close();
    server.close();
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
