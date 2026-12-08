// node slide.mjs slides.html scene lang out.png  (facts.json next to this file fills {KEYS})
import puppeteer from 'puppeteer-core';
import path from 'node:path';
import fs from 'node:fs';
const [html, scene, lang, out] = process.argv.slice(2);
const facts = fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), 'facts.json'), 'utf8');
const browser = await puppeteer.launch({ executablePath: '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--hide-scrollbars'] });
const page = await browser.newPage();
await page.setViewport({ width: 1920, height: 1080, deviceScaleFactor: 2 });
await page.goto('file://' + path.resolve(html) + `?s=${scene}&lang=${lang}&facts=${encodeURIComponent(facts)}`, { waitUntil: 'networkidle0' });
await page.screenshot({ path: out });
await browser.close();
