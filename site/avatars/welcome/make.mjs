// Makes the welcome stickers for the Discord bot: each set below is drawn by the
// Avatar Lab itself in headless Chrome, as a transparent GIF and an animated WebP
// of 320 × 320, and listed in welcome.json.
//   node site/avatars/welcome/make.mjs
// Needs Google Chrome, Python 3 (to serve the lab) and img2webp (brew install webp).

import { spawn, execFileSync } from 'node:child_process';
import { writeFileSync, mkdirSync, rmSync, statSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

const here = dirname(fileURLToPath(import.meta.url));
const lab = dirname(here);
const SIZE = 320, FPS = 20, MIN_SECONDS = 2.2, LIMIT = 512 * 1024;

const SETS = [
  { mascot: 'communication', text: 'HEY!', clip: 'Join', face: 'happy', sticker: { place: 'above', entrance: 'pop', bubble: true, delay: 0.5 } },
  { mascot: 'render', text: 'WELCOME!', clip: 'Celebrate', sticker: { place: 'above', entrance: 'bounce', delay: 0.2 } },
  { mascot: 'terrain', text: 'HI!', clip: 'Happy', sticker: { place: 'right', entrance: 'wiggle', size: 'l', delay: 0.1 } },
  { mascot: 'world', text: 'YO!', clip: 'Jump', sticker: { place: 'above', entrance: 'pop', size: 'l', delay: 0.45 } },
  { mascot: 'communication', text: 'SUP?', clip: 'Bounce', face: 'wink', sticker: { place: 'above', entrance: 'type', bubble: true, delay: 0.1 } },
  { mascot: 'render', text: 'HELLO THERE', clip: 'Idle_B', sticker: { place: 'above', entrance: 'type', bubble: true, size: 's', delay: 0.2 } },
  { mascot: 'terrain', text: 'WELCOME!', clip: 'Join', sticker: { place: 'above', entrance: 'bounce', delay: 0.6 } },
  { mascot: 'world', text: 'HEY!', clip: 'Happy', sticker: { place: 'right', entrance: 'wiggle', bubble: true, delay: 0.2 } },
  { mascot: 'communication', text: 'WELCOME!', clip: 'Spin', face: 'joyful', sticker: { place: 'above', entrance: 'pop', delay: 0.9 } },
  { mascot: 'world', text: 'HELLO!', clip: 'Join', sticker: { place: 'above', entrance: 'type', bubble: true, delay: 0.7 } },
  { mascot: 'terrain', text: 'YO!', clip: 'Bounce', face: 'joyful', sticker: { place: 'left', entrance: 'pop', size: 'l', delay: 0.15 } },
  { mascot: 'render', text: 'HI!', clip: 'Surprised', face: 'happy', sticker: { place: 'right', entrance: 'pop', bubble: true, size: 'l', delay: 0.3 } },
];

const PAGE = `async (set, size, fps, minSeconds) => {
  const L = window.massifLab, X = L.X;
  await document.fonts.load('700 30px Fredoka');
  const c = L.characters().find((x) => x.id === set.mascot);
  const k = c.colors;
  const color = set.sticker.color || (set.sticker.bubble ? k.shade : k.base);
  const char = { ...c, stickers: [L.ST.normalize({ text: set.text, color, ...set.sticker })] };
  let list = X.frames(L.lib, { kind: 'clip', name: set.clip, fps });
  if (set.face) list = list.map((f) => ({ ...f, face: f.face === 'neutral' ? set.face : f.face }));
  // Short clips hold their last pose while the sticker settles.
  const last = list[list.length - 1];
  while (list.length < Math.round(minSeconds * fps)) list.push({ ...last, t: list.length / fps });
  const images = await X.rasterFrames(char, list, { size, background: 'none', alphaOk: true });
  const gif = X.gif(images, fps, true);
  const zip = await X.pngSequence(images, 'f');
  const url = (b) => new Promise((r) => { const f = new FileReader(); f.onload = () => r(f.result.split(',')[1]); f.readAsDataURL(b); });
  return { gif: await url(gif), zip: await url(zip) };
}`;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const port = 8790 + Math.floor(Math.random() * 100);
const server = spawn('python3', ['-m', 'http.server', String(port), '--bind', '127.0.0.1', '-d', lab], { stdio: 'ignore' });
const profile = join(tmpdir(), `massif-welcome-${port}`);
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', ['--headless=new', `--remote-debugging-port=${port + 1000}`, `--user-data-dir=${profile}`, '--no-first-run', 'about:blank'], { stdio: 'ignore' });
try {
  let ws;
  for (let i = 0; i < 60 && !ws; i++) {
    try {
      const page = (await (await fetch(`http://127.0.0.1:${port + 1000}/json`)).json()).find((t) => t.type === 'page');
      if (page) ws = new WebSocket(page.webSocketDebuggerUrl);
    } catch { /* not up yet */ }
    await sleep(250);
  }
  if (!ws) throw new Error('Chrome did not start.');
  if (ws.readyState !== WebSocket.OPEN) await new Promise((r) => ws.addEventListener('open', r));
  console.log('Chrome is up.');
  let id = 0;
  const pending = new Map();
  ws.addEventListener('message', (m) => { const d = JSON.parse(m.data); if (pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); } });
  const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
  await send('Page.navigate', { url: `http://127.0.0.1:${port}/` });
  await sleep(2500);
  const manifest = [];
  const only = process.env.ONLY ? process.env.ONLY.split(',').map(Number) : null;
  for (const [n, set] of SETS.entries()) {
    if (only && !only.includes(n + 1)) continue;
    const base = `${String(n + 1).padStart(2, '0')}-${set.mascot}-${set.text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`;
    const r = await send('Runtime.evaluate', { expression: `(${PAGE})(${JSON.stringify(set)}, ${SIZE}, ${FPS}, ${MIN_SECONDS})`, awaitPromise: true, returnByValue: true });
    const v = r.result?.result?.value;
    if (!v) throw new Error(`${base}: ${JSON.stringify(r.result?.exceptionDetails || r)}`);
    writeFileSync(join(here, `${base}.gif`), Buffer.from(v.gif, 'base64'));
    const tmp = join(profile, base);
    mkdirSync(tmp, { recursive: true });
    writeFileSync(join(tmp, 'f.zip'), Buffer.from(v.zip, 'base64'));
    execFileSync('unzip', ['-q', '-o', 'f.zip'], { cwd: tmp });
    const frames = readdirSync(join(tmp, 'f')).sort().map((f) => join(tmp, 'f', f));
    // Lossy with its alpha kept; lower the quality until it fits Discord's limit.
    for (const q of [80, 70, 60, 50]) {
      execFileSync('img2webp', ['-loop', '0', '-lossy', '-q', String(q), '-d', String(Math.round(1000 / FPS)), ...frames, '-o', join(here, `${base}.webp`)]);
      if (statSync(join(here, `${base}.webp`)).size < LIMIT) break;
    }
    const sizes = [statSync(join(here, `${base}.gif`)).size, statSync(join(here, `${base}.webp`)).size];
    console.log(base, sizes.map((s) => `${Math.round(s / 1024)} KB`).join(' / '), sizes.some((s) => s >= LIMIT) ? 'TOO BIG' : '');
    manifest.push({ file: `${base}.gif`, webp: `${base}.webp`, mascot: set.mascot, text: set.text, size: SIZE });
  }
  writeFileSync(join(here, 'welcome.json'), JSON.stringify({ format: 'massif-welcome-stickers', version: 1, stickers: manifest }, null, 2) + '\n');
  ws.close();
} finally {
  chrome.kill();
  server.kill();
  await sleep(500);
  rmSync(profile, { recursive: true, force: true });
}
