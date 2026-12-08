// Record the demo as numbered frames, one folder per scene, driving the page
// with a virtual clock so every frame is exactly 1/FPS apart.
// usage: node record.mjs http://127.0.0.1:8791/app/ frames_en en timings_en.json [scene ...]
import puppeteer from 'puppeteer-core';
import fs from 'node:fs';
import path from 'node:path';
const [base, outDir, lang = 'en', timingsFile, ...only] = process.argv.slice(2);
// scene lengths and the moment each narration line starts, from `make.py LANG timings`
const TM = JSON.parse(fs.readFileSync(timingsFile, 'utf8'));
const W = 1920, H = 1080, FPS = 25;
const browser = await puppeteer.launch({
  executablePath: '/usr/bin/google-chrome', headless: 'new',
  args: ['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--hide-scrollbars', `--window-size=${W},${H}`],
});
const page = await browser.newPage();
await page.evaluateOnNewDocument(() => {
  let on = false, now = 0, base = 0, dbase = 0, seq = 1e9, timers = [], rafs = [];
  const rp = performance.now.bind(performance), rd = Date.now.bind(Date);
  const st = window.setTimeout.bind(window), ct = window.clearTimeout.bind(window);
  const raf = window.requestAnimationFrame.bind(window), caf = window.cancelAnimationFrame.bind(window);
  performance.now = () => (on ? base + now : rp());
  Date.now = () => (on ? dbase + now : rd());
  window.setTimeout = (fn, ms = 0, ...a) => { if (!on) return st(fn, ms, ...a); timers.push({ id: seq, t: now + ms, fn: () => fn(...a) }); return seq++; };
  window.clearTimeout = (id) => { if (id >= 1e9) timers = timers.filter((t) => t.id !== id); else ct(id); };
  window.requestAnimationFrame = (fn) => { if (!on) return raf(fn); rafs.push({ id: seq, fn }); return seq++; };
  window.cancelAnimationFrame = (id) => { if (id >= 1e9) rafs = rafs.filter((t) => t.id !== id); else caf(id); };
  window.__vtOn = () => { base = rp(); dbase = rd(); on = true; };
  window.__vtStep = (dt) => {
    const end = now + dt;
    for (;;) {
      timers.sort((a, b) => a.t - b.t);
      if (!timers.length || timers[0].t > end) break;
      const t = timers.shift(); now = Math.max(now, t.t); try { t.fn(); } catch (e) { console.error(e); }
    }
    now = end;
    const r = rafs; rafs = [];
    for (const f of r) { try { f.fn(base + now); } catch (e) { console.error(e); } }
  };
});
await page.setViewport({ width: W, height: H, deviceScaleFactor: 1 });
page.on('pageerror', (e) => console.error('pageerror', e.message));
await page.goto(`${base}#car`, { waitUntil: 'networkidle2', timeout: 90000 });
await page.waitForFunction('window.__cl && window.__cl.idle() && document.querySelector("#count").textContent !== "…"', { timeout: 90000 });
await new Promise((r) => setTimeout(r, 1500));
await page.evaluate(() => window.__vtOn());

const ev = (fn, ...a) => page.evaluate(fn, ...a);
let dir = null, n = 0;
async function frames(seconds, each) {
  const total = Math.round(seconds * FPS);
  for (let i = 0; i < total; i++) {
    if (each) await each(i / FPS, i);
    await ev((dt) => window.__vtStep(dt), 1000 / FPS);
    await new Promise((r) => setTimeout(r, 30));
    await page.screenshot({ path: path.join(dir, `f${String(n++).padStart(5, '0')}.jpg`), type: 'jpeg', quality: 93, optimizeForSpeed: true });
  }
}
const at = (marks) => { const done = new Set(); return async (t) => { for (const [when, fn] of marks) if (t >= when && !done.has(when)) { done.add(when); await fn(); } }; };
// waitForFunction polls on requestAnimationFrame, which the virtual clock owns: poll by hand
async function settle(extraMs = 2500) {
  for (let i = 0; i < 600; i++) {
    if (await ev(() => window.__cl.idle())) break;
    await ev(() => window.__vtStep(1)); await new Promise((r) => setTimeout(r, 100));
  }
  for (let t = 0; t < extraMs; t += 100) { await ev(() => window.__vtStep(100)); await new Promise((r) => setTimeout(r, 20)); }
}
const load = async (id) => { await ev((id) => window.__cl.load(id), id); await new Promise((r) => setTimeout(r, 200)); await settle(); };

const scenes = {
  // the number appears
  async count({ dur }) {
    await frames(dur, at([[1.0, () => ev(() => { window.__cl.load('automotive02'); })]]));
  },
  // every digit, scrolling
  async digits({ dur }) {
    await frames(dur, async (t) => {
      if (t === 0) await ev(() => window.__cl.digits());
      await ev((t) => { const b = document.getElementById('obox'); b.scrollTop = Math.max(0, (t - 0.8) * 260); }, t);
    });
    await ev(() => window.__cl.close());
  },
  async galaxy({ dur }) {
    await load('busybox');
    await frames(dur);
  },
  async collapse({ dur, lines }) {
    const arms = await ev(() => window.__cl.arms());
    await frames(dur, at([
      [1.6, () => ev((a) => window.__cl.set(a, 1), arms[1])],
      [4.6, () => ev((a) => window.__cl.set(a, -1), arms[2])],
      [lines[1] + 0.6, () => ev(() => window.__cl.set('CONFIG_FEATURE_WGET_STATUSBAR', 1))],
      [lines[1] + 4.0, () => ev((a) => window.__cl.set(a, 1), arms[0])],
    ]));
  },
  async neural({ dur, lines }) {
    await load('cnn');
    await frames(dur, at([
      [3.5, () => ev(() => window.__cl.set('Layer10', -1))],
      [6.0, () => ev(() => window.__cl.set('Layer9', -1))],
      [lines[1] - 0.2, () => ev(() => window.__cl.random())],
    ]));
    await ev(() => window.__cl.close());
  },
};
for (const name of Object.keys(scenes)) {
  if (only.length && !only.includes(name)) continue;
  dir = path.join(outDir, name); fs.rmSync(dir, { recursive: true, force: true }); fs.mkdirSync(dir, { recursive: true }); n = 0;
  const t0 = Date.now();
  await scenes[name](TM[name]);
  console.log(`${name}: ${n} frames (${(n / FPS).toFixed(1)} s) in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}
await browser.close();
