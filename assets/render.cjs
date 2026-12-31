// Build-time only. The viewer has no browser or JavaScript dependency.
const { chromium } = require(process.env.PWCORE || 'playwright-core');
const { join } = require('node:path');
const { writeFileSync, readFileSync } = require('node:fs');
const read = name => readFileSync(join(__dirname, name), 'utf8');
const save = (name, data) => writeFileSync(join(__dirname, name), data);

async function makeWebpSample(page) {
  const webp = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 960;
    canvas.height = 720;
    const context = canvas.getContext('2d');
    context.fillStyle = '#145c71';
    context.fillRect(0, 0, 960, 720);
    context.fillStyle = '#f7ecca';
    context.fillRect(100, 100, 240, 320);
    return canvas.toDataURL('image/webp', 0.9).split(',')[1];
  });
  save('../tests/samples/road.webp', Buffer.from(webp, 'base64'));
}

// A second 24 MP workload with natural texture and no tiled rows.
// This is a resampled site image, not an original camera file.
async function makePhotoSample(page) {
  const data = readFileSync(join(__dirname, '../site/media/tide.webp')).toString('base64');
  const jpeg = await page.evaluate(async encoded => {
    const image = new Image();
    image.src = 'data:image/webp;base64,' + encoded;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = 6000;
    canvas.height = 4000;
    const context = canvas.getContext('2d');
    const width = image.height * 1.5;
    context.drawImage(image, (image.width - width) / 2, 0, width, image.height, 0, 0, 6000, 4000);
    return canvas.toDataURL('image/jpeg', 0.87).split(',')[1];
  }, data);
  save('../tests/samples/coast-24MP.jpg', Buffer.from(jpeg, 'base64'));
}

async function render(page, svg, size, mask) {
  return page.evaluate(async ({ svg, size, mask }) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const sized = svg.replace('<svg ', '<svg width="' + size + '" height="' + size + '" ');
    const image = new Image();
    image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(sized);
    await image.decode();
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    const pixels = () => context.getImageData(0, 0, size, size).data;
    if (mask) {
      return Array.from(pixels().filter((value, index) => index % 4 === 3));
    }
    return {
      png: canvas.toDataURL().split(',')[1],
      rgba: size === 64 ? Array.from(pixels()) : null,
    };
  }, { svg, size, mask });
}

async function makeMasks(page) {
  // The declaration order matches the indices in src/paint/symbols.rs.
  const icons = [];
  for (const [name, path] of Object.entries(JSON.parse(read('symbols.json')))) {
    const width = name === 'more' ? 3.5 : 1.72;
    const svg = '<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg">' +
      '<path d="' + path + '" fill="none" stroke="white" stroke-width="' + width +
      '" stroke-linejoin="round" stroke-linecap="round"/></svg>';
    const alpha = await render(page, svg, 48, true);
    if (!alpha.some(Boolean)) throw new Error('Empty symbol: ' + name);
    icons.push(Buffer.from(alpha));
  }
  save('symbols.bin', Buffer.concat(icons));
}

async function makeIcon(page) {
  const logo = read('logo.svg');
  const sizes = [16, 24, 32, 48, 64, 128, 256];
  // ICONDIR, one ICONDIRENTRY per size, then the PNG image payloads.
  const header = Buffer.alloc(6 + sizes.length * 16);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  const parts = [header];
  let offset = header.length;
  for (const [index, size] of sizes.entries()) {
    const { png, rgba } = await render(page, logo, size, false);
    const bytes = Buffer.from(png, 'base64');
    const entry = 6 + index * 16;
    header[entry] = header[entry + 1] = size % 256;
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(bytes.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += bytes.length;
    parts.push(bytes);
    if (rgba) save('logo.rgba', Buffer.from(rgba));
  }
  save('BlinkView.ico', Buffer.concat(parts));
}

async function main() {
  const channel = process.argv.includes('--edge') ? 'msedge' : undefined;
  const browser = await chromium.launch({ headless: true, channel });
  try {
    const page = await browser.newPage();
    if (!process.argv.includes('--icon-only')) {
      await makeWebpSample(page);
      if (process.argv.includes('--jpeg-bench')) await makePhotoSample(page);
      await makeMasks(page);
    }
    await makeIcon(page);
  } finally {
    await browser.close();
  }
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
