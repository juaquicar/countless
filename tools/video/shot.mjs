// usage: node shot.mjs URL OUT.png [W H] [clicks...]  — clicks are feature names to toggle in order
import puppeteer from 'puppeteer-core';
const [url, out, w = 1600, h = 900, ...clicks] = process.argv.slice(2);
const b = await puppeteer.launch({ executablePath: '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--enable-unsafe-swiftshader'] });
const p = await b.newPage();
await p.setViewport({ width: +w, height: +h, deviceScaleFactor: 1 });
p.on('console', (m) => console.log('console:', m.text()));
p.on('pageerror', (e) => console.log('pageerror:', e.message));
const t0 = Date.now();
await p.goto(url, { waitUntil: 'load' });
await p.waitForFunction(() => document.querySelector('#busy').style.display === 'none' && document.querySelector('#count').textContent !== '…', { timeout: 300000 });
console.log('loaded in', Date.now() - t0, 'ms');
for (const c of clicks) {
  await p.evaluate((name) => { document.querySelector('#search').value = name; document.querySelector('#search').dispatchEvent(new Event('input')); }, c);
  await new Promise((r) => setTimeout(r, 200));
  await p.evaluate(() => document.querySelector('.row .tog').click());
  await new Promise((r) => setTimeout(r, 1800));
}
await new Promise((r) => setTimeout(r, 1500));
console.log(await p.evaluate(() => document.querySelector('#count').textContent + ' | ' + document.querySelector('#stats').textContent));
await p.screenshot({ path: out });
await b.close();
