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

async function metricValue(row, column) {
  return Number((await row.getAttribute('data-values')).split(',')[column]).toFixed(2);
}

async function checkChart(page, column) {
  const expected = await metricValue(page.locator('.highlight'), column);
  const active = page.locator('[data-metric][aria-pressed=true]');
  assert((await active.getAttribute('aria-label')).includes(expected));
  assert.equal(await page.locator('.highlight .value').textContent(), expected);
  assert.equal(await active.locator('small').textContent(), column === 2 ? 'MiB' : 'ms');
  const readings = await page.locator('[data-values]').evaluateAll((rows, index) => rows.map(row => ({
    value: Number(row.dataset.values.split(',')[index]),
    text: row.querySelector('.value').textContent,
    width: row.querySelector('.bar rect').getBoundingClientRect().width,
    track: row.querySelector('.bar').getBoundingClientRect().width,
  })), column);
  assert.equal(readings.length, 7);
  const max = await page.locator('[data-values]').evaluateAll((rows, memory) =>
    Math.max(...rows.flatMap(row => row.dataset.values.split(',').map(Number)
      .slice(memory ? 2 : 0, memory ? 3 : 2))), column === 2);
  for (const item of readings) {
    assert.equal(item.text, item.value.toFixed(2));
    assert(item.track > 0 && Math.abs(item.width - item.track * item.value / max) < 1,
      'Bar length must match its label regardless of scroll position');
  }
}

const server = http.createServer(async (request, response) => {
  const url = new URL(request.url, 'http://localhost');
  const name = url.pathname.slice(prefix.length) + (url.pathname.endsWith('/') ? 'index.html' : '');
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

async function checkSlideshow(browser) {
  const page = await browser.newPage({ reducedMotion: 'no-preference' });
  page.setDefaultTimeout(6000);
  page.on('pageerror', err => faults.push(String(err)));
  await page.clock.install({ time: new Date('2026-01-01T00:00:00Z') });
  await page.clock.pauseAt(new Date('2026-01-01T00:01:00Z'));
  await page.goto('http://127.0.0.1:' + server.address().port + prefix);
  // Wait for the first visibility callback before advancing the page clock.
  await page.evaluate(() => new Promise(resolve => {
    const observer = new IntersectionObserver(() => {
      observer.disconnect();
      resolve();
    });
    observer.observe(document.querySelector('.hero'));
  }));
  const thumbs = page.locator('.thumbs button');
  const selected = index => thumbs.nth(index - 1).getAttribute('aria-pressed');
  const advance = async index => {
    await page.clock.fastForward(2999);
    assert.equal(await selected(index === 1 ? 3 : index - 1), 'true');
    await page.clock.fastForward(1);
    await page.locator('.thumbs button:nth-child(' + index + ')[aria-pressed=true]').waitFor();
  };
  for (const index of [2, 3, 1]) await advance(index);
  await thumbs.first().press('Space');
  assert.equal(await thumbs.first().getAttribute('aria-description'), 'Play slideshow');
  await page.clock.fastForward(9000);
  assert.equal(await selected(1), 'true');
  await thumbs.first().press('Enter');
  await page.clock.fastForward(2200);
  await thumbs.nth(1).press('Enter');
  await page.locator('.thumbs button:nth-child(2)[aria-pressed=true]').waitFor();
  await advance(3);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.locator('.thumbs [aria-description="Play slideshow"]').waitFor();
  await page.clock.fastForward(9000);
  assert.equal(await selected(3), 'true');
  await page.close();
}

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
  assert.equal(await page.locator('.hero .caption, .hero output, .hero .counter, .hero .file').count(), 0);
  assert.equal(await page.locator('.hero button').count(), 3);
  assert.equal(await page.locator('.thumbs button[aria-label]').count(), 3);
  const control = page.locator('.thumbs [aria-pressed=true]');
  const label = reduced ? (zh ? '播放轮播' : 'Play slideshow') : (zh ? '暂停轮播' : 'Pause slideshow');
  assert.equal(await control.getAttribute('aria-description'), label);
  if (!reduced) await control.evaluate(button => button.click());
  const checkSize = async () => {
    const size = await page.evaluate(() => document.documentElement.scrollWidth);
    assert(size <= width, lang + ' ' + width + ' overflow ' + size);
  };
  await checkSize();
  assert.equal(await page.locator('html').getAttribute('lang'), lang);
  assert.equal(await page.locator('h1').count(), 1);
  await page.waitForSelector('[data-moment-mounted]', { state: 'attached' });
  await page.keyboard.press('Tab');
  assert(await page.locator('.skip').evaluate(link => {
    const rect = link.getBoundingClientRect();
    return document.activeElement === link && document.elementFromPoint(rect.x + 8, rect.y + 8) === link;
  }), 'The skip link should be the first visible Tab target');
  await checkChart(page, 0);
  const cta = await page.locator('.actions .btn--primary').boundingBox();
  assert(cta.y + cta.height <= height, 'Download must be visible at ' + width);
  assert(await page.locator('.actions .btn-row').evaluate(el => el.scrollWidth <= el.clientWidth + 1),
    'Downloads must fit their column at ' + width);
  assert.equal(await page.locator('#menu').isVisible(), mobile);
  if (mobile) {
    for (const button of await page.locator('.thumbs button').all()) {
      const box = await button.boundingBox();
      assert(box.width >= 44 && box.height >= 44, 'Touch targets must be at least 44px');
    }
    await page.locator('#menu').press('Enter');
    assert(await page.locator('#navigation').isVisible());
    assert(await page.locator('#navigation a').first().evaluate(el => el === document.activeElement));
    await page.keyboard.press('Escape');
    assert(!await page.locator('#navigation').isVisible());
  }
  await page.locator('.thumbs button').first().focus();
  await page.keyboard.press('ArrowRight');
  await page.waitForSelector('.scene.tide:not([hidden])');
  await page.keyboard.press('ArrowRight');
  await page.waitForSelector('.scene.dune:not([hidden])');
  await page.keyboard.press('ArrowRight');
  await page.waitForSelector('.scene.alpine:not([hidden])');
  await page.locator('.thumbs button').nth(1).click();
  await page.locator('.thumbs button').last().click();
  await page.waitForFunction(() => document.querySelectorAll('.scene:not([hidden])').length === 1 &&
    !document.querySelector('.scene.dune').hidden);
  assert.equal(await page.locator('.thumbs [aria-pressed=true]').count(), 1);
  assert.equal(await page.locator('.crest:not([hidden])').count(), 1);
  const offsets = await page.evaluate(() => {
    const sky = document.querySelector('.scene.dune');
    const ridge = document.querySelector('.crest.dune img');
    const style = getComputedStyle(sky);
    const r = ridge.getBoundingClientRect();
    const s = sky.getBoundingClientRect();
    const [px, py] = style.objectPosition.split(' ').map(parseFloat);
    const ratio = sky.naturalWidth / sky.naturalHeight;
    const size = Math.max(s.height, s.width / ratio);
    const x = (s.width - size * ratio) * px / 100;
    const y = (s.height - size) * py / 100;
    return [sky.currentSrc === ridge.currentSrc, r.height - size, r.x - s.x - x, r.y - s.y - y];
  });
  assert(offsets[0] && offsets.slice(1).every(delta => Math.abs(delta) < 1), 'Panorama alignment ' + offsets);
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
  for (const index of [1, 2, 0]) {
    const reading = await metricValue(page.locator('[data-values]').first(), index);
    await page.locator('[data-metric]').nth(index).click();
    assert.equal(await page.locator('.value').first().textContent(), reading);
    await checkChart(page, index);
  }
  const method = page.locator('.method');
  const chartTop = await page.locator('.chart').evaluate(el => el.offsetTop);
  await method.press('Enter');
  await page.locator('#method-info:popover-open').waitFor();
  assert.equal(await page.locator('.chart').evaluate(el => el.offsetTop), chartTop);
  await page.keyboard.press('Escape');
  assert(await method.evaluate(el => el === document.activeElement));
  await method.click();
  await page.locator('#method-info button').click();
  assert.equal(await page.locator('#method-info:popover-open').count(), 0);
  for (const summary of await page.locator('summary').all()) await summary.click();
  await checkSize();
  const problems = await page.evaluate(async () => {
    await Promise.all([...document.images].map(img => {
      img.loading = 'eager';
      return img.decode().catch(() => {});
    }));
    return [
      ...[...document.images].filter(img => img.src && !img.naturalWidth).map(img => img.src),
      ...[...document.querySelectorAll('.thumbs img')].filter(img =>
        img.currentSrc.endsWith('-thumb.webp') && (img.clientWidth > 192 || img.clientHeight > 88))
        .map(img => 'Undersized thumbnail ' + img.currentSrc),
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

async function checkArticles(browser, lang) {
  const base = 'http://127.0.0.1:' + server.address().port;
  const rootUrl = base + prefix + (lang === 'zh-CN' ? 'zh-CN/' : '');
  const page = await browser.newPage({ reducedMotion: 'reduce' });
  page.setDefaultTimeout(8000);
  page.on('pageerror', error => faults.push(String(error)));
  page.on('response', res => { if (!res.ok() && res.status() >= 400) faults.push(res.url()); });
  await page.route('**/*', route => {
    if (new URL(route.request().url()).origin === base) return route.continue();
    faults.push(route.request().url());
    return route.abort();
  });
  for (const name of ['download', 'features', 'performance', 'guide', 'faq', 'changelog']) {
    await page.goto(rootUrl + name + '/');
    assert.equal(await page.locator('h1').count(), 1);
    assert.equal(await page.locator('html').getAttribute('lang'), lang);
    assert.equal(await page.locator('article section').count(), await page.locator('.contents a').count());
    await page.locator('article details').evaluateAll(items => items.forEach(d => { d.open = true; }));
    await page.evaluate(() => Promise.all([...document.images].map(img => {
      img.loading = 'eager';
      return img.decode();
    })));
    for (const width of [1440, 1024, 880, 768, 390, 320]) {
      await page.setViewportSize({ width, height: width < 500 ? 844 : 900 });
      const problem = await page.evaluate(() => {
        const doc = document.documentElement;
        if (doc.scrollWidth > doc.clientWidth + 1) return 'page overflow';
        for (const el of document.querySelectorAll('table, pre, article, .nav__bar, .package')) {
          if (el.scrollWidth > el.clientWidth + 1) return el.tagName + ' overflow';
        }
        const nav = document.querySelector('#navigation').getBoundingClientRect();
        const rectangle = selector => document.querySelector(selector).getBoundingClientRect();
        if (nav.width && (nav.left < rectangle('.nav .brand').right ||
            nav.right > rectangle('.nav__tools').left)) return 'navigation overlap';
        return '';
      });
      assert(!problem, [lang, name, width, problem].join(' '));
    }
    const menu = page.locator('#menu');
    const nav = page.locator('#navigation');
    await menu.press('Enter');
    assert(await nav.isVisible());
    // Flush any media-query change queued by the last resize.
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(resolve)));
    assert.equal(await menu.getAttribute('aria-expanded'), 'true');
    assert(await nav.locator('a').first().evaluate(el => el === document.activeElement));
    await page.keyboard.press('Escape');
    assert(!await nav.isVisible());
    assert(await menu.evaluate(el => el === document.activeElement));
    await menu.press('Enter');
    await page.setViewportSize({ width: 1024, height: 900 });
    await page.locator('#menu[aria-expanded="false"]').waitFor({ state: 'attached' });
    await page.setViewportSize({ width: 320, height: 844 });
    assert(!await nav.isVisible());
    await page.locator('.locale').click();
    assert.equal(await page.locator('html').getAttribute('lang'), lang === 'en' ? 'zh-CN' : 'en');
    assert(new URL(page.url()).pathname.includes('/' + name + '/'));
    assert.deepEqual(faults, []);
    console.log('Passed', lang, name, 'desktop and mobile');
  }
  await page.close();
}

(async () => {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  let browser;
  try {
    browser = await chromium.launch();
    await checkSlideshow(browser);
    for (const lang of ['en', 'zh-CN']) {
      for (const [w, h] of [[1440, 900], [1280, 720], [1024, 768], [820, 1180], [768, 1024],
        [390, 844], [320, 640]]) await verify(browser, lang, w, h);
      await checkArticles(browser, lang);
    }
  } finally {
    if (browser) await browser.close();
    server.close();
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
