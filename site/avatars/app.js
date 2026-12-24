// Massif Avatar Lab: pose, animate and export Massif's mascots.

import { BUILT_IN, toAvatarJson, fromAvatarJson, cloneCharacter } from './lib/characters.js';
import { avatarMarkup, svgDocument, FACES, FACE_NAMES, REST } from './lib/render.js';
import { BUILT_IN_CLIPS, BUILT_IN_STATES, OVERLAYS, LANES, composeClip } from './lib/clips.js';
import { Player } from './lib/player.js';
import * as X from './lib/exporters.js';
import * as ST from './lib/stickers.js';

const $ = (s, el = document) => el.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const store = {
  get(k, d) { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private mode */ } },
};
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)');

// ---------- Library ----------

const customChars = store.get('massif-avatars:characters', []).map((c) => { try { return fromAvatarJson(c); } catch { return null; } }).filter(Boolean);
const customClips = store.get('massif-avatars:clips', {});
const customStates = store.get('massif-avatars:states', {});

const lib = { clips: {}, states: {} };
function rebuildLib() {
  lib.clips = { ...BUILT_IN_CLIPS };
  for (const [name, def] of Object.entries(customClips)) lib.clips[name] = def.steps ? composeClip(def.steps, BUILT_IN_CLIPS) : def;
  lib.states = { ...BUILT_IN_STATES, ...customStates };
}
rebuildLib();

const characters = () => [...BUILT_IN, ...customChars];
// Stickers of the built-in mascots are kept apart; one's own avatars keep theirs in their .avatar.json.
const builtInStickers = store.get('massif-avatars:stickers', {});
for (const c of BUILT_IN) c.stickers = (builtInStickers[c.id] || []).map(ST.normalize);
let current = characters().find((c) => c.id === store.get('massif-avatars:selected', 'communication')) || BUILT_IN[0];

const player = new Player(lib);
for (const m of ['playState', 'playClip']) {
  const f = player[m].bind(player);
  player[m] = (name) => { f(name); resetStickers(); };
}
const ui = { stickerT0: 0, stickerSel: 0, tab: 'avatar', photo: false, clipSel: 'Idle_A', stateSel: 'idle', follow: false, pointer: null, composer: null, exp: { kind: 'state', name: 'idle', seconds: 6, format: 'webm', size: 512, fps: 30, background: 'none' }, photoOpts: { face: 'neutral', ry: 0, rx: 0, rz: 0, zoom: 1, background: 'none', color: '#1E2A47', format: 'png', size: 1024 } };
let uidN = 0;
const uid = () => `u${++uidN}`;

function thumb(c, pose = {}, opts = {}) {
  return `<svg viewBox="${opts.viewBox || '6 6 190 190'}" aria-hidden="true">${avatarMarkup(c, { ...REST, ...pose }, { uid: uid(), face: opts.face || 'neutral', silhouette: opts.silhouette, t: 0.6, stickers: opts.stickers, stickerOpts: { still: true } })}</svg>`;
}

function saveStickers() {
  if (BUILT_IN.includes(current)) {
    builtInStickers[current.id] = current.stickers;
    store.set('massif-avatars:stickers', builtInStickers);
  } else saveChars();
}

// Stickers come in again from the start whenever something new plays.
function resetStickers() { ui.stickerT0 = player.time; }

function setAccent() {
  const r = document.documentElement.style;
  r.setProperty('--accent', current.colors.shade);
  r.setProperty('--accent-soft', mixHex(current.colors.light, '#FFFFFF', 0.78));
  r.setProperty('--glow', mixHex(current.background, '#1E2A47', 0.55));
  $('#brand-dot').style.background = current.colors.base;
  $('#tab-mini').innerHTML = thumb(current);
  $('#tab-name').textContent = current.name;
  $('#p-face-mini').innerHTML = thumb(current, {}, { face: player.faceOverride || 'neutral' });
}

function mixHex(a, b, u) {
  const p = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const [x, y] = [p(a), p(b)];
  return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * u).toString(16).padStart(2, '0')).join('');
}

function saveChars() { store.set('massif-avatars:characters', customChars.map(toAvatarJson)); }
function saveClips() { store.set('massif-avatars:clips', customClips); }
function saveStates() { store.set('massif-avatars:states', customStates); }

function select(c) {
  current = c;
  store.set('massif-avatars:selected', c.id);
  setAccent();
  render();
}

// ---------- Toast, dialog, files ----------

let toastTimer;
function toast(msg) {
  const t = $('#toast');
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, 3200);
}

function dialog(html, bind) {
  const d = $('#dialog');
  d.innerHTML = html;
  bind?.(d);
  d.querySelectorAll('[data-close]').forEach((b) => b.addEventListener('click', () => d.close()));
  d.showModal();
  return d;
}

function download(blob, name) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 4000);
}

function pickFile(accept) {
  return new Promise((resolve) => {
    const input = $('#file-input');
    input.accept = accept;
    input.value = '';
    input.onchange = async () => {
      const f = input.files[0];
      if (!f) return resolve(null);
      try { resolve({ name: f.name, data: JSON.parse(await f.text()) }); } catch { toast('That file is not valid JSON.'); resolve(null); }
    };
    input.click();
  });
}

const icon = {
  edit: '<svg viewBox="0 0 16 16"><path d="M10.5 2.5l3 3L6 13H3v-3z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>',
  up: '<svg viewBox="0 0 16 16"><path d="M8 11V2.5M4.5 6 8 2.5 11.5 6M2.5 10.5v3h11v-3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  down: '<svg viewBox="0 0 16 16"><path d="M8 2.5V11M4.5 7.5 8 11l3.5-3.5M2.5 10.5v3h11v-3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  copy: '<svg viewBox="0 0 16 16"><rect x="5" y="5" width="8.5" height="8.5" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M3 10.5V3.5A1 1 0 0 1 4 2.5h6.5" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>',
  book: '<svg viewBox="0 0 16 16"><path d="M2.5 3h4A1.5 1.5 0 0 1 8 4.5V13a1.5 1.5 0 0 0-1.5-1.5h-4zM13.5 3h-4A1.5 1.5 0 0 0 8 4.5V13a1.5 1.5 0 0 1 1.5-1.5h4z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>',
  plus: '<svg viewBox="0 0 16 16"><path d="M8 3v10M3 8h10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>',
  play: '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M4.5 2.8v10.4L13 8z" fill="currentColor"/></svg>',
  pause: '<svg viewBox="0 0 16 16" width="12" height="12"><rect x="3.5" y="2.5" width="3" height="11" rx="1" fill="currentColor"/><rect x="9.5" y="2.5" width="3" height="11" rx="1" fill="currentColor"/></svg>',
  x: '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>',
};

function header(title, extra = '') {
  return `<p class="kicker">${esc(current.name)}</p><div class="title-row"><h1>${title}</h1>${extra}</div>`;
}

// ---------- Views ----------

const SHEET = [
  ['Front', {}], ['3/4 right', { ry: 35 }], ['Right profile', { ry: 80 }], ['Back', { ry: 180 }],
  ['Left profile', { ry: -80 }], ['3/4 left', { ry: -35 }], ['From above', { rx: 30 }], ['From below', { rx: -30 }],
  ['Silhouette', {}, true], ['Silhouette 3/4', { ry: 35 }, true],
];

// Each view is a button that turns the avatar on the stage to it.
function sheetTiles(face, withSilhouettes) {
  return SHEET.filter((v) => withSilhouettes || !v[2]).map(([label, pose, sil]) => {
    const i = SHEET.findIndex((v) => v[0] === label);
    return `<button class="tile clickable${ui.view === i && player.handPose ? ' selected' : ''}" data-view="${i}" type="button" title="Show this view on the stage"><div class="frame">${thumb(current, pose, { face, silhouette: sil })}</div><span class="label">${label}</span></button>`;
  }).join('');
}

function viewAvatar() {
  const list = characters();
  const tiles = list.map((c) => `<button class="tile${c === current ? ' selected' : ''}" data-char="${esc(c.id)}" type="button" title="${esc(c.tagline || '')}">${thumb(c)}<span class="label">${esc(c.name)}</span></button>`).join('');
  return `${header('Avatars', '<button class="help" data-act="about" type="button" aria-label="What is this?">?</button>')}
  <section class="card" aria-label="Choose an avatar">
    <div class="card-head"><span>Double-click to edit</span><small>${list.length}</small></div>
    <div class="grid c3">${tiles}<button class="tile add" data-act="add" type="button" aria-label="Add an avatar">+</button></div>
    <div class="btn-row">
      <button class="btn" data-act="edit" type="button">${icon.edit}Edit</button>
      <button class="btn" data-act="import-avatar" type="button">${icon.up}Import a .avatar.json</button>
      <button class="btn" data-act="draft" type="button" title="Put a working copy in the address, to share it or give it to an agent">${icon.copy}Draft</button>
      <a class="btn plain" href="guide.md" target="_blank">${icon.book}Guide</a>
    </div>
    <p class="note">${esc(current.tagline || '')} An imported avatar keeps its body, colours, facets and eyes; the faces and animations are the lab's own.</p>
  </section>
  <section class="card sheet">
    <p class="section-title">Character sheet</p>
    <p class="section-note">Click a view to turn the avatar to it on the stage; Play lets it go on.</p>
    <div class="scroller"><div class="grid c3">${sheetTiles('neutral', true)}</div></div>
    <p class="section-title" style="margin-top:22px">Faces</p>
    <div class="scroller"><div class="grid c3">${FACE_NAMES.map((f) => `<button class="tile clickable${player.faceOverride === f ? ' selected' : ''}" data-face="${f}" type="button"><div class="frame">${thumb(current, {}, { face: f })}</div><span class="label">${f}</span></button>`).join('')}</div></div>
  </section>`;
}

function field(key, label, unit, value, step = 1) {
  return `<div class="field"><label><span class="scrub" data-scrub="${key}" data-step="${step}">↔</span>${label}</label><div class="num"><input type="number" data-pose="${key}" value="${value}" step="${step}"><span>${unit}</span></div></div>`;
}

function viewPose() {
  const p = player.last.pose;
  const r = (v, d = 0) => Number(v.toFixed(d));
  return `${header('Pose')}
  <p class="section-note">Drag the avatar on the stage, from any tab, to turn it and see it from another side: what it does pauses. Refine the pose here with the values. Play, or a double-click on the stage, makes it go on.</p>
  <section class="card"><h2>Head rotation</h2><p class="note" style="margin:0 0 6px">Labels marked ↔ can be scrubbed.</p>
    ${field('rx', 'Rotation X', '°', r(p.rx))}${field('ry', 'Rotation Y', '°', r(p.ry))}${field('rz', 'Rotation Z', '°', r(p.rz))}
  </section>
  <section class="card"><h2>Position and size</h2><p class="note" style="margin:0 0 6px">In the character's units; it is 200 tall at rest.</p>
    ${field('x', 'X position', '', r(p.x))}${field('y', 'Y position', '', r(p.y))}${field('zoom', 'Zoom', '×', r(p.zoom, 2), 0.05)}
    <div class="btn-row"><button class="btn" data-act="rest" type="button">Back to rest</button></div>
  </section>
  <section class="card"><div class="opt-row"><span>Follows the pointer</span><input type="checkbox" class="switch" data-act="follow" ${ui.follow ? 'checked' : ''}></div></section>`;
}

function timeline(clipName) {
  const c = lib.clips[clipName];
  if (!c) return '';
  const D = c.duration;
  const step = D > 2.5 ? 1 : 0.5;
  let ruler = '';
  for (let t = 0; t <= D + 1e-6; t += step) ruler += `<span style="left:${(t / D) * 100}%">${t.toFixed(2)} s</span>`;
  const lanes = LANES.map((lane) => {
    if (lane.name === 'Face') {
      const fs = c.faces || [];
      const segs = fs.map(([t, f], i) => { const end = i + 1 < fs.length ? fs[i + 1][0] : D; return `<div class="face-key" style="left:${(t / D) * 100}%;width:calc(${((end - t) / D) * 100}% - 2px)">${f}</div>`; }).join('');
      return `<div class="lane"><b>Face</b><div class="lane-track" data-seek="${esc(clipName)}">${segs}</div></div>`;
    }
    const times = new Set();
    for (const ch of lane.channels) for (const k of c.tracks[ch] || []) times.add(k[0]);
    const keys = [...times].map((t) => `<i class="key" style="left:${(t / D) * 100}%"></i>`).join('');
    return `<div class="lane"><b>${lane.name}</b><div class="lane-track" data-seek="${esc(clipName)}">${keys}</div></div>`;
  }).join('');
  return `<div class="timeline"><div class="ruler" data-seek="${esc(clipName)}">${ruler}</div><div class="timeline-body" data-clip="${esc(clipName)}">${lanes}<div class="playhead" data-playhead="${esc(clipName)}"></div></div></div>`;
}

function viewStates() {
  const st = lib.states[ui.stateSel] || lib.states.idle;
  const opts = Object.entries(lib.states).map(([n, s]) => `<option value="${esc(n)}" ${n === ui.stateSel ? 'selected' : ''}>${esc(n)} · ${s.clips.length} clip${s.clips.length > 1 ? 's' : ''}</option>`).join('');
  const items = st.clips.map(([c, rep]) => `<div class="list-item${player.mode === 'state' && player.stateName === ui.stateSel && player.clipName === c ? ' on' : ''}"><span>${esc(c)}${rep > 1 ? ` <small>×${rep}</small>` : ''}</span><small>${(lib.clips[c]?.duration || 0).toFixed(2)} s</small></div>`).join('');
  const shown = player.mode === 'state' && player.stateName === ui.stateSel ? player.clipName : st.clips[0]?.[0];
  return `${header('States')}
  <section class="card"><div class="card-head"><span>State</span></div>
    <select id="state-sel" style="width:100%">${opts}</select>
    <div class="btn-row">
      <button class="btn" data-act="play-state" type="button">${icon.play}Play</button>
      <button class="btn" data-act="new-state" type="button">${icon.plus}New state</button>
      <button class="btn" data-act="import-state" type="button">${icon.up}Import a .state.json</button>
      <button class="btn" data-act="export-state" type="button">${icon.down}.state.json</button>
      ${customStates[ui.stateSel] ? `<button class="btn plain" data-act="delete-state" type="button">Delete</button>` : ''}
    </div>
  </section>
  <section class="card"><div class="card-head"><span>${esc(ui.stateSel)}</span><small>${st.mode === 'shuffle' ? 'Shuffled' : 'In order'}</small></div>
    <div class="list">${items}</div>
    ${shown ? timeline(shown) : ''}
  </section>`;
}

function composerCard() {
  const comp = ui.composer;
  if (!comp) return '';
  const clipOpts = (sel) => Object.keys(BUILT_IN_CLIPS).map((c) => `<option ${c === sel ? 'selected' : ''}>${c}</option>`).join('');
  const faceOpts = (sel) => `<option value="">Its own faces</option>` + FACE_NAMES.map((f) => `<option value="${f}" ${f === sel ? 'selected' : ''}>${f}</option>`).join('');
  const steps = comp.steps.map((s, i) => `<div class="step"><b>${i + 1}</b><select data-step-clip="${i}">${clipOpts(s.clip)}</select><select data-step-face="${i}">${faceOpts(s.face)}</select><button class="sq" data-step-del="${i}" type="button" aria-label="Remove">${icon.x}</button></div>`).join('');
  const total = composeClip(comp.steps, BUILT_IN_CLIPS).duration;
  return `<section class="card"><h2>Combine clips</h2><p class="note" style="margin:0 0 8px">One clip after another, each with its own faces or one you choose. ${total.toFixed(2)} s in all.</p>
    <div class="field" style="border:0"><label>Name</label><input class="text" id="comp-name" value="${esc(comp.name)}"></div>
    <div class="steps">${steps}</div>
    <div class="btn-row"><button class="btn" data-act="comp-add" type="button">${icon.plus}Add a step</button><button class="btn" data-act="comp-preview" type="button">${icon.play}Preview</button><span class="grow"></span><button class="btn plain" data-act="comp-cancel" type="button">Cancel</button><button class="btn" data-act="comp-save" type="button" style="background:var(--ink);color:#fff;border-color:var(--ink)">Save clip</button></div>
  </section>`;
}

function viewClips() {
  const c = lib.clips[ui.clipSel] ? ui.clipSel : 'Idle_A';
  ui.clipSel = c;
  const opts = Object.keys(lib.clips).map((n) => `<option value="${esc(n)}" ${n === c ? 'selected' : ''}>${esc(n)} · ${lib.clips[n].duration.toFixed(2)} s${customClips[n] ? ' · mine' : ''}</option>`).join('');
  const usedBy = Object.entries(lib.states).filter(([, s]) => s.clips.some(([x]) => x === c)).map(([n]) => `<button class="tag" data-play-state="${esc(n)}" type="button">${esc(n)}</button>`).join('') || '<span class="note">No state plays it yet.</span>';
  return `${header('Clips')}
  <section class="card"><div class="card-head"><span>Clip</span></div>
    <select id="clip-sel" style="width:100%">${opts}</select>
    <div class="btn-row">
      <button class="btn" data-act="play-clip" type="button">${icon.play}Play</button>
      <button class="btn" data-act="new-clip" type="button">${icon.plus}New clip</button>
      <button class="btn" data-act="dup-clip" type="button">${icon.copy}Duplicate to edit</button>
      <button class="btn" data-act="import-clip" type="button">${icon.up}Import a .clip.json</button>
      <button class="btn" data-act="export-clip" type="button">${icon.down}.clip.json</button>
      ${customClips[c] ? `<button class="btn plain" data-act="delete-clip" type="button">Delete</button>` : ''}
    </div>
  </section>
  ${composerCard()}
  <section class="card"><div class="card-head"><span>Used by</span></div><div>${usedBy}</div>${timeline(c)}</section>`;
}

function viewFaces() {
  const sel = player.faceOverride;
  const f = sel || 'neutral';
  const auto = `<button class="tile clickable${!sel ? ' selected' : ''}" data-face="" type="button"><div class="frame">${thumb(current, {}, { face: 'neutral' })}</div><span class="label">Auto</span></button>`;
  const change = [['neutral', 0], ['neutral', 0.5], ['neutral', 1], [f, 1], [f, 0.5], [f, 0]].map(([face, b]) => `<div class="tile"><div class="frame">${thumb(current, { blink: b }, { face })}</div></div>`).join('');
  return `${header('Faces')}
  <section class="card sheet"><div class="card-head"><span>Built-in faces</span><small>${FACE_NAMES.length}</small></div>
    <p class="section-note">Click a face to wear it; Auto lets each clip choose.</p>
    <div class="scroller"><div class="grid c3">${auto}${FACE_NAMES.map((n) => `<button class="tile clickable${sel === n ? ' selected' : ''}" data-face="${n}" type="button"><div class="frame">${thumb(current, {}, { face: n })}</div><span class="label">${n}</span></button>`).join('')}</div></div>
  </section>
  <section class="card sheet"><p class="section-title">Face sheet · ${f}</p>
    <div class="scroller"><div class="grid c3">${sheetTiles(f, false)}</div></div>
    <p class="section-title" style="margin-top:20px">Small size</p>
    <div style="display:flex;gap:14px;align-items:flex-end"><div style="width:40px">${thumb(current, {}, { face: f })}</div><div style="width:24px">${thumb(current, {}, { face: f })}</div><span class="note" style="margin:0">40 px · 24 px</span></div>
    <p class="section-title" style="margin-top:20px">Blink</p>
    <div class="grid c3">${[0, 0.5, 1].map((b) => `<div class="tile"><div class="frame">${thumb(current, { blink: b }, { face: f })}</div><span class="label">${Math.round(b * 100)} %</span></div>`).join('')}</div>
    <p class="section-title" style="margin-top:20px">Change of face · neutral → ${f}</p>
    <p class="section-note">The new face comes in under a blink.</p>
    <div class="grid c3">${change}</div>
  </section>`;
}

function seg(name, options, value) {
  return `<div class="seg" data-seg="${name}">${options.map(([v, l]) => `<button type="button" data-v="${v}" class="${String(v) === String(value) ? 'on' : ''}">${l}</button>`).join('')}</div>`;
}

function viewExport() {
  const e = ui.exp;
  const names = e.kind === 'clip' ? Object.keys(lib.clips) : Object.keys(lib.states);
  if (!names.includes(e.name)) e.name = names[0];
  const opts = names.map((n) => `<option ${n === e.name ? 'selected' : ''}>${esc(n)}</option>`).join('');
  const noMp4 = !X.videoSupport('mp4');
  const alphaNote = {
    svg: 'An animated SVG plays in any browser, keeps the transparency and stays sharp at any size.',
    webm: 'WebM keeps the transparency (VP9 with alpha), for OBS, DaVinci Resolve, Premiere or a web page.',
    mp4: noMp4 ? 'This browser cannot record MP4: use Chrome 126+, Edge or Safari, or choose WebM.' : 'MP4 has no transparency: a transparent background becomes the character\'s colour.',
    gif: 'GIF keeps a hard-edged transparency; for Discord and forums.',
    png: 'A ZIP of numbered PNG frames with transparency, for any video editor.',
  }[e.format];
  return `${header('Export')}
  <section class="card"><h2>Character</h2><p class="note" style="margin:4px 0 14px">The body, the colours and the eyes, to bring it back here or to draw it elsewhere.</p>
    <button class="btn primary" data-act="download-avatar" type="button">${icon.down}Download ${esc(current.id)}.avatar.json</button>
  </section>
  <section class="card"><h2>Animation</h2><p class="note" style="margin:4px 0 6px">A clip played once, or a state for a few seconds.</p>
    <div class="opt-row"><span>Play</span>${seg('kind', [['state', 'State'], ['clip', 'Clip']], e.kind)}</div>
    <div class="opt-row"><span>${e.kind === 'clip' ? 'Clip' : 'State'}</span><select id="exp-name">${opts}</select></div>
    ${e.kind === 'state' ? `<div class="opt-row"><span>Length</span>${seg('seconds', [[4, '4 s'], [6, '6 s'], [10, '10 s'], [16, '16 s']], e.seconds)}</div>` : ''}
    <div class="opt-row"><span>Format</span>${seg('format', [['svg', 'SVG'], ['webm', 'WebM'], ['mp4', 'MP4'], ['gif', 'GIF'], ['png', 'PNG']], e.format)}</div>
    <div class="opt-row"><span>Size</span>${seg('size', [[256, '256'], [512, '512'], [1024, '1024']], e.size)}</div>
    <div class="opt-row"><span>Frames per second</span>${seg('fps', [[24, '24'], [30, '30'], [60, '60']], e.fps)}</div>
    <div class="opt-row"><span>Background</span>${seg('background', [['none', 'None'], ['solid', 'Colour'], ['stage', 'Stage']], e.background)}</div>
    <p class="note" style="margin:6px 0 14px">${alphaNote}</p>
    <button class="btn primary" data-act="export-anim" type="button">${icon.down}Download</button>
    <div class="progress-line" id="exp-progress" hidden><div></div></div>
  </section>
  <section class="card"><h2>Picture</h2><p class="note" style="margin:4px 0 14px">Pose the avatar, frame it, choose a background and save it as PNG or SVG.</p>
    <button class="btn secondary" data-act="photo" type="button">Open Photo Mode</button>
  </section>
  <section class="card"><h2>Use it</h2>
    <p class="note" style="margin:4px 0 0">In a web page, an animated SVG works as an image:</p>
    <pre class="code mono">&lt;img src="${esc(current.id)}-idle.svg" width="128" alt="${esc(current.name)}"&gt;</pre>
    <p class="note">In a video editor, drop the WebM or the PNG frames over your footage. The mascots belong to Massif and are free to use in videos, maps and posts about your work.</p>
  </section>`;
}

function viewPhoto() {
  const o = ui.photoOpts;
  const range = (k, min, max, step, label, unit) => `<div class="field"><label>${label}</label><div style="display:flex;gap:8px;align-items:center"><input type="range" data-photo="${k}" min="${min}" max="${max}" step="${step}" value="${o[k]}"><span class="note" style="margin:0;min-width:34px">${o[k]}${unit}</span></div></div>`;
  return `<p class="kicker">${esc(current.name)}</p><div class="title-row"><h1>Photo Mode</h1><span class="grow"></span><button class="btn" data-act="photo-exit" type="button">Exit</button></div>
  <section class="card"><h2>Pose</h2><p class="note" style="margin:0 0 4px">Orientation of the avatar.</p>
    ${range('ry', -90, 90, 1, 'Turn', '°')}${range('rx', -40, 40, 1, 'Tilt', '°')}${range('rz', -30, 30, 1, 'Lean', '°')}</section>
  <section class="card"><h2>Framing</h2><p class="note" style="margin:0 0 4px">How much of the picture it fills.</p>${range('zoom', 0.5, 1.6, 0.05, 'Zoom', '×')}</section>
  <section class="card"><h2>Face</h2><p class="note" style="margin:0 0 8px">The face shown in the picture.</p>
    <div>${FACE_NAMES.map((f) => `<button class="tag" data-photo-face="${f}" type="button" style="${o.face === f ? 'border-color:var(--accent);color:var(--accent)' : ''}">${f}</button>`).join('')}</div></section>
  <section class="card"><h2>Background</h2>
    <div class="opt-row"><span>Style</span>${seg('photo-bg', [['none', 'Transparent'], ['solid', 'Solid'], ['stage', 'Gradient'], ['random', 'Random']], o.background)}</div>
    ${o.background === 'solid' || o.background === 'random' ? `<div class="opt-row"><span>Colour</span><input type="color" id="photo-color" value="${o.color}"></div>` : ''}</section>
  <section class="card">
    <div class="opt-row"><span>Export format</span>${seg('photo-format', [['png', 'PNG'], ['svg', 'SVG']], o.format)}</div>
    <div class="opt-row"><span>Resolution</span>${seg('photo-size', [[512, '512 px'], [1024, '1024 px'], [2048, '2048 px']], o.size)}</div>
    <div style="margin-top:12px"><button class="btn primary" data-act="photo-take" type="button">Take a picture</button></div>
  </section>`;
}

function viewStickers() {
  const list = current.stickers;
  const sel = list[ui.stickerSel] ? ui.stickerSel : list.length ? 0 : -1;
  ui.stickerSel = sel;
  const s = list[sel];
  const pre = ST.presets(current).map((p, i) => `<button class="tile clickable" data-preset="${i}" type="button" title="Add this sticker"><div class="frame">${thumb(current, {}, { viewBox: '-38 -52 276 276', stickers: [p], face: p.entrance === 'wiggle' ? 'joyful' : 'happy' })}</div><span class="label">${esc(p.text)}</span></button>`).join('');
  const items = list.map((x, i) => `<div class="list-item${i === sel ? ' on' : ''}" data-sticker-sel="${i}" style="cursor:pointer"><span><b>${esc(x.text)}</b> <small>${x.place} · ${x.entrance}${x.delay ? ` · ${x.delay} s` : ''}</small></span><button type="button" data-sticker-del="${i}" aria-label="Remove">${icon.x}</button></div>`).join('') || '<p class="note" style="margin:0">No sticker yet: pick a preset or add your own.</p>';
  const k = current.colors;
  const swatches = [k.base, k.light, k.shade, k.accent, '#FFD23F', '#FFFFFF'];
  const editor = s ? `<section class="card"><h2>Edit ${esc(s.text)}</h2>
    <div class="field" style="border:0"><label>Text</label><input class="text" id="st-text" maxlength="24" value="${esc(s.text)}"></div>
    <div class="opt-row"><span>Place</span>${seg('st-place', [['above', 'Above'], ['behind', 'Behind'], ['left', 'Left'], ['right', 'Right'], ...(s.place === 'custom' ? [['custom', 'Moved']] : [])], s.place)}</div>
    <div class="opt-row"><span>Comes in</span>${seg('st-entrance', [['pop', 'Pop'], ['bounce', 'Bounce'], ['type', 'Type on'], ['wiggle', 'Wiggle']], s.entrance)}</div>
    <div class="opt-row"><span>After</span>${seg('st-delay', [[0, '0 s'], [0.3, '0.3 s'], [0.6, '0.6 s'], [1, '1 s'], [2, '2 s']], s.delay)}</div>
    <div class="opt-row"><span>Size</span>${seg('st-size', [['s', 'S'], ['m', 'M'], ['l', 'L']], s.size)}</div>
    <div class="opt-row"><span>Colour</span><span style="display:flex;gap:6px;align-items:center">${swatches.map((c) => `<button type="button" class="swatch${c.toLowerCase() === s.color.toLowerCase() ? ' on' : ''}" data-st-color="${c}" style="background:${c}" aria-label="${c}"></button>`).join('')}<input type="color" id="st-color" value="${s.color}"></span></div>
    <div class="opt-row"><span>Speech bubble</span><input type="checkbox" class="switch" id="st-bubble" ${s.bubble ? 'checked' : ''}></div>
    <div class="btn-row"><button class="btn" data-act="st-replay" type="button">${icon.play}Play its entrance</button></div>
    <p class="note">Drag a sticker on the stage to put it anywhere. Stickers come with every export, and in the .avatar.json.</p>
  </section>` : '';
  return `${header('Stickers')}
  <p class="section-note">Big rounded words that come in with the mascot, like a chat sticker.</p>
  <section class="card sheet"><div class="card-head"><span>Presets for ${esc(current.name)}</span><small>click to add</small></div>
    <div class="grid c3">${pre}</div></section>
  <section class="card"><div class="card-head"><span>On ${esc(current.name)}</span><small>${list.length} / 8</small></div>
    <div class="list">${items}</div>
    <div class="btn-row"><button class="btn" data-act="st-add" type="button">${icon.plus}Add a sticker</button>${list.length ? '<button class="btn plain" data-act="st-clear" type="button">Remove all</button>' : ''}</div></section>
  ${editor}`;
}

const VIEWS = { avatar: viewAvatar, pose: viewPose, states: viewStates, clips: viewClips, faces: viewFaces, stickers: viewStickers, export: viewExport };

let renderedView = '';
function render() {
  const view = $('#view');
  const top = view.scrollTop;
  // The grids of faces and avatars scroll in boxes of their own: keep where each one was, as the view's own scroll is kept, when the same view is drawn again.
  const key = ui.photo ? 'photo' : ui.tab;
  const inner = key === renderedView ? [...view.querySelectorAll('.scroller')].map((el) => el.scrollTop) : [];
  view.innerHTML = ui.photo ? viewPhoto() : VIEWS[ui.tab]();
  view.querySelectorAll('.scroller').forEach((el, i) => { if (inner[i]) el.scrollTop = inner[i]; });
  view.scrollTop = top;
  renderedView = key;
  document.querySelectorAll('#tabs button').forEach((b) => b.classList.toggle('on', !ui.photo && b.dataset.tab === ui.tab));
  if (ui.tab === 'pose' && !ui.photo) bindScrubs();
}

// ---------- Stage ----------

const stageSvg = $('#stage-svg');
function stagePose() {
  if (ui.photo) {
    const o = ui.photoOpts;
    return { pose: { ...REST, ry: +o.ry, rx: +o.rx, rz: +o.rz, zoom: +o.zoom }, face: o.face };
  }
  const s = player.last;
  let pose = s.pose;
  if (ui.follow && ui.pointer) pose = { ...pose, ry: pose.ry + ui.pointer[0] * 32, rx: pose.rx + ui.pointer[1] * 20 };
  return { pose, face: s.face };
}

let lastT = performance.now();
let lastFace = null;
function frame(now) {
  const dt = Math.min(0.1, (now - lastT) / 1000);
  lastT = now;
  if (!reduceMotion.matches || player.playing) player.tick(reduceMotion.matches ? 0 : dt);
  const { pose, face } = stagePose();
  stageSvg.innerHTML = avatarMarkup(current, pose, { face, uid: 'stage', shadow: true, t: player.time, silhouette: !ui.photo && ui.stageSil && !!player.handPose, stickers: current.stickers, stickerT: ui.photo ? 10 : player.time - ui.stickerT0, stickerOpts: { grab: !ui.photo, still: ui.photo } });
  updatePlayer();
  if (face !== lastFace) { lastFace = face; }
  requestAnimationFrame(frame);
}

function updatePlayer() {
  const c = player.clip;
  const d = c ? c.duration : 0;
  const t = Math.min(player.clipTime, d);
  $('#p-state').textContent = player.mode === 'state' ? player.stateName : 'clip';
  $('#p-clip').textContent = player.clipName || '';
  $('#chip-state').textContent = ui.photo ? 'photo' : player.mode === 'state' ? player.stateName : player.clipName;
  $('#p-time').textContent = `${t.toFixed(1)} s / ${d.toFixed(1)} s`;
  $('#p-bar').style.width = d ? `${(t / d) * 100}%` : '0';
  $('#p-posed').hidden = !player.handPose;
  const playing = player.playing && !player.handPose;
  const btn = $('#p-play');
  if (btn.dataset.state !== String(playing)) {
    btn.dataset.state = String(playing);
    btn.innerHTML = playing ? icon.pause : icon.play;
    btn.setAttribute('aria-label', playing ? 'Pause' : 'Play');
  }
  document.querySelectorAll('[data-playhead]').forEach((ph) => {
    const on = ph.dataset.playhead === player.clipName;
    ph.hidden = !on;
    if (on && d) ph.style.left = `calc(64px + (100% - 64px) * ${t / d})`;
  });
}

// Dragging the avatar turns it, to look at it from another side; a
// double-click lets it play again.
let drag = null;
// A sticker on the stage is dragged where it should go.
let stickerDrag = null;
function svgPoint(e) {
  const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(stageSvg.getScreenCTM().inverse());
  return [p.x, p.y];
}
stageSvg.addEventListener('pointerdown', (e) => {
  const g = e.target.closest('[data-sticker]');
  if (!g || ui.photo) return;
  e.stopImmediatePropagation();
  const i = +g.dataset.sticker;
  const s = current.stickers[i];
  const a = ST.anchor(s);
  const [x, y] = svgPoint(e);
  stickerDrag = { i, dx: a.x - x, dy: a.y - y };
  ui.stickerSel = i;
  stageSvg.setPointerCapture(e.pointerId);
}, true);
stageSvg.addEventListener('pointermove', (e) => {
  if (!stickerDrag) return;
  e.stopImmediatePropagation();
  const s = current.stickers[stickerDrag.i];
  const [x, y] = svgPoint(e);
  Object.assign(s, ST.normalize({ ...s, place: 'custom', x: x + stickerDrag.dx, y: y + stickerDrag.dy }));
}, true);
stageSvg.addEventListener('pointerup', (e) => {
  if (!stickerDrag) return;
  e.stopImmediatePropagation();
  stickerDrag = null;
  saveStickers();
  if (ui.tab === 'stickers') render();
}, true);
stageSvg.addEventListener('pointerdown', (e) => {
  if (ui.photo) return;
  const p = player.last.pose;
  player.handPose = { x: 0, y: 0, rx: p.rx, ry: ((p.ry % 360) + 540) % 360 - 180, rz: 0, zoom: 1 };
  drag = { x: e.clientX, y: e.clientY, ry: player.handPose.ry, rx: p.rx };
  stageSvg.setPointerCapture(e.pointerId);
  stageSvg.classList.add('dragging');
  $('#stage-hint').classList.add('used');
});
stageSvg.addEventListener('pointermove', (e) => {
  if (!drag) return;
  player.handPose.ry = drag.ry + (e.clientX - drag.x) * 0.6;
  player.handPose.rx = Math.max(-40, Math.min(40, drag.rx + (e.clientY - drag.y) * 0.3));
});
stageSvg.addEventListener('pointerup', () => {
  drag = null;
  stageSvg.classList.remove('dragging');
  if (ui.tab === 'pose' && !ui.photo) render();
});
stageSvg.addEventListener('dblclick', () => { player.handPose = null; player.playing = true; ui.stageSil = false; render(); });
$('#stage').addEventListener('pointermove', (e) => {
  const r = stageSvg.getBoundingClientRect();
  const cx = r.left + r.width / 2, cy = r.top + r.height * 0.55;
  ui.pointer = [Math.max(-1, Math.min(1, (e.clientX - cx) / (r.width / 2))), Math.max(-1, Math.min(1, (e.clientY - cy) / (r.height / 2)))];
});

// ---------- Player bar ----------

$('#p-play').addEventListener('click', () => {
  if (player.handPose) { player.handPose = null; player.playing = true; ui.stageSil = false; render(); return; }
  if (!player.playing && player.clipTime === 0 && !player.clipName) player.playState(player.stateName);
  player.playing = !player.playing;
});
$('#p-stop').addEventListener('click', () => player.stop());
$('#p-state').addEventListener('click', () => { ui.photo = false; ui.tab = 'states'; ui.stateSel = player.stateName; render(); });
$('#p-clip').addEventListener('click', () => { ui.photo = false; ui.tab = 'clips'; ui.clipSel = player.clipName; ui.composer = null; render(); });
document.querySelectorAll('[data-overlay]').forEach((b) => b.addEventListener('click', () => player.overlay(OVERLAYS[b.dataset.overlay])));
const faceMenu = $('#p-face-menu');
$('#p-face').addEventListener('click', (e) => {
  e.stopPropagation();
  faceMenu.innerHTML = ['', ...FACE_NAMES].map((f) => `<button type="button" data-face="${f}" class="${(player.faceOverride || '') === f ? 'on' : ''}"><span class="mini">${thumb(current, {}, { face: f || 'neutral' })}</span>${f || 'Auto'}</button>`).join('');
  faceMenu.hidden = !faceMenu.hidden;
});
document.addEventListener('click', () => { faceMenu.hidden = true; });
faceMenu.addEventListener('click', (e) => { const b = e.target.closest('[data-face]'); if (b) setFace(b.dataset.face); });

function setFace(f) {
  player.faceOverride = f || null;
  $('#p-face-name').textContent = f || 'Auto';
  $('#p-face-mini').innerHTML = thumb(current, {}, { face: f || 'neutral' });
  faceMenu.hidden = true;
  if (ui.tab === 'faces' || ui.tab === 'avatar') render();
}

$('#tabs').addEventListener('click', (e) => {
  const b = e.target.closest('[data-tab]');
  if (!b) return;
  ui.tab = b.dataset.tab;
  ui.photo = false;
  render();
  $('#view').scrollTop = 0;
});
$('#photo-btn').addEventListener('click', () => openPhoto());

function openPhoto() {
  const p = player.last;
  Object.assign(ui.photoOpts, { ry: Math.round(((p.pose.ry + 540) % 360) - 180), rx: Math.round(p.pose.rx), rz: Math.round(p.pose.rz), face: p.face });
  ui.photoOpts.ry = Math.max(-90, Math.min(90, ui.photoOpts.ry));
  ui.photo = true;
  render();
}

// ---------- Panel events ----------

const view = $('#view');

view.addEventListener('dblclick', (e) => {
  const t = e.target.closest('[data-char]');
  if (t) editCharacter();
});

view.addEventListener('click', async (e) => {
  const char = e.target.closest('[data-char]');
  if (char) { const c = characters().find((x) => x.id === char.dataset.char); if (c && c !== current) select(c); return; }
  const face = e.target.closest('[data-face]');
  if (face) { setFace(face.dataset.face); return; }
  const pre = e.target.closest('[data-preset]');
  if (pre) {
    if (current.stickers.length >= 8) { toast('Eight stickers at most.'); return; }
    current.stickers.push(ST.presets(current)[+pre.dataset.preset]);
    ui.stickerSel = current.stickers.length - 1;
    saveStickers(); resetStickers(); render();
    return;
  }
  const sdel = e.target.closest('[data-sticker-del]');
  if (sdel) { current.stickers.splice(+sdel.dataset.stickerDel, 1); saveStickers(); render(); return; }
  const ssel = e.target.closest('[data-sticker-sel]');
  if (ssel) { ui.stickerSel = +ssel.dataset.stickerSel; render(); return; }
  const sw = e.target.closest('[data-st-color]');
  if (sw) { editSticker({ color: sw.dataset.stColor }); return; }
  const v = e.target.closest('[data-view]');
  if (v) {
    const [, pose, sil] = SHEET[+v.dataset.view];
    player.handPose = { x: 0, y: 0, zoom: 1, rx: pose.rx || 0, ry: pose.ry || 0, rz: 0 };
    ui.view = +v.dataset.view;
    ui.stageSil = !!sil;
    render();
    return;
  }
  const ps = e.target.closest('[data-play-state]');
  if (ps) { player.playState(ps.dataset.playState); ui.stateSel = ps.dataset.playState; ui.tab = 'states'; render(); return; }
  const segB = e.target.closest('[data-seg] button');
  if (segB) { onSeg(segB.parentElement.dataset.seg, segB.dataset.v); return; }
  const seek = e.target.closest('[data-seek]');
  if (seek) {
    const r = seek.getBoundingClientRect();
    const name = seek.dataset.seek;
    const c = lib.clips[name];
    if (player.clipName !== name) {
      if (player.mode === 'state' && lib.states[player.stateName]?.clips.some(([x]) => x === name)) player.start(name);
      else player.playClip(name);
    }
    player.clipTime = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * c.duration;
    player.from = null;
    return;
  }
  const del = e.target.closest('[data-step-del]');
  if (del) { ui.composer.steps.splice(+del.dataset.stepDel, 1); render(); return; }
  const pf = e.target.closest('[data-photo-face]');
  if (pf) { ui.photoOpts.face = pf.dataset.photoFace; render(); return; }
  const act = e.target.closest('[data-act]');
  if (act && act.tagName !== 'INPUT') await onAct(act.dataset.act, act);
});

view.addEventListener('change', (e) => {
  const t = e.target;
  if (t.id === 'state-sel') { ui.stateSel = t.value; player.playState(t.value); render(); }
  else if (t.id === 'clip-sel') { ui.clipSel = t.value; ui.composer = null; player.playClip(t.value); render(); }
  else if (t.id === 'exp-name') ui.exp.name = t.value;
  else if (t.id === 'photo-color') ui.photoOpts.color = t.value;
  else if (t.id === 'st-bubble') editSticker({ bubble: t.checked });
  else if (t.id === 'st-color') editSticker({ color: t.value });
  else if (t.dataset.act === 'follow') ui.follow = t.checked;
  else if (t.dataset.stepClip !== undefined) { ui.composer.steps[+t.dataset.stepClip].clip = t.value; render(); }
  else if (t.dataset.stepFace !== undefined) { ui.composer.steps[+t.dataset.stepFace].face = t.value || null; }
  else if (t.id === 'comp-name') ui.composer.name = t.value;
});

view.addEventListener('input', (e) => {
  const t = e.target;
  if (t.dataset.pose) setHandPose(t.dataset.pose, parseFloat(t.value));
  if (t.id === 'st-text') editSticker({ text: t.value || 'HI!' });
  if (t.dataset.photo) { ui.photoOpts[t.dataset.photo] = parseFloat(t.value); t.nextElementSibling.textContent = t.value + (t.dataset.photo === 'zoom' ? '×' : '°'); }
});

function setHandPose(key, v) {
  if (!Number.isFinite(v)) return;
  if (!player.handPose) { const p = player.last.pose; player.handPose = { x: p.x, y: p.y, rx: p.rx, ry: p.ry, rz: p.rz, zoom: p.zoom }; }
  player.handPose[key] = v;
}

function bindScrubs() {
  view.querySelectorAll('[data-scrub]').forEach((s) => {
    s.addEventListener('pointerdown', (e) => {
      const key = s.dataset.scrub;
      const step = parseFloat(s.dataset.step);
      const input = view.querySelector(`[data-pose="${key}"]`);
      const x0 = e.clientX;
      const v0 = parseFloat(input.value) || 0;
      s.setPointerCapture(e.pointerId);
      const move = (ev) => {
        const v = Math.round((v0 + ((ev.clientX - x0) / 2) * step) / step) * step;
        input.value = Number(v.toFixed(2));
        setHandPose(key, v);
      };
      const up = () => { s.removeEventListener('pointermove', move); s.removeEventListener('pointerup', up); };
      s.addEventListener('pointermove', move);
      s.addEventListener('pointerup', up);
    });
  });
}

function onSeg(name, v) {
  const e = ui.exp;
  const o = ui.photoOpts;
  switch (name) {
    case 'kind': e.kind = v; e.name = v === 'clip' ? (player.clipName || 'Idle_A') : player.stateName; break;
    case 'seconds': e.seconds = +v; break;
    case 'format': e.format = v; break;
    case 'size': e.size = +v; break;
    case 'fps': e.fps = +v; break;
    case 'background': e.background = v; break;
    case 'photo-bg':
      o.background = v;
      if (v === 'random') o.color = '#' + Array.from({ length: 3 }, () => Math.floor(90 + Math.random() * 140).toString(16).padStart(2, '0')).join('');
      break;
    case 'photo-format': o.format = v; break;
    case 'photo-size': o.size = +v; break;
    case 'st-place': editSticker({ place: v }); return;
    case 'st-entrance': editSticker({ entrance: v }); return;
    case 'st-delay': editSticker({ delay: +v }); return;
    case 'st-size': editSticker({ size: v }); return;
  }
  render();
}

async function onAct(act, el) {
  switch (act) {
    case 'about':
      dialog(`<h3>Massif Avatar Lab</h3><p>Massif's four mascots, one for each workspace: Communication, Render, Terrain and World. Pose them, play their states and clips, give them a face, and download them as animated SVG, WebM, MP4, GIF or PNG for your videos, thumbnails and posts.</p><p>Everything happens in your browser; your own avatars and clips stay in this browser's storage.</p><div class="btn-row"><button class="btn" data-close type="button">Close</button></div>`);
      break;
    case 'add': {
      const c = cloneCharacter(current);
      c.name = `${current.name} copy`;
      c.id = uniqueId(c.id + '-copy');
      c.tagline = 'Your own copy: double-click to change its colours.';
      customChars.push(c); saveChars(); select(c); editCharacter();
      break;
    }
    case 'edit': editCharacter(); break;
    case 'import-avatar': {
      const f = await pickFile('.json,application/json');
      if (!f) break;
      try {
        const c = fromAvatarJson(f.data);
        c.id = uniqueId(c.id);
        customChars.push(c); saveChars(); select(c);
        toast(`${c.name} imported.`);
      } catch (err) { toast(err.message); }
      break;
    }
    case 'draft': {
      const data = btoa(unescape(encodeURIComponent(JSON.stringify(toAvatarJson(current))))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
      history.replaceState(null, '', `#avatar=${data}`);
      try { await navigator.clipboard.writeText(location.href); toast('A working copy is in the address, and the link is copied.'); } catch { toast('A working copy is in the address.'); }
      break;
    }
    case 'rest': player.handPose = { ...REST, x: 0, y: 0, rx: 0, ry: 0, rz: 0, zoom: 1 }; render(); break;
    case 'play-state': player.playState(ui.stateSel); render(); break;
    case 'new-state': newState(); break;
    case 'import-state': {
      const f = await pickFile('.json,application/json');
      if (!f) break;
      const s = f.data;
      if (s?.format !== 'massif-state' || !Array.isArray(s.clips)) { toast('Not a Massif .state.json file.'); break; }
      const clips = s.clips.filter((c) => Array.isArray(c) && lib.clips[c[0]]).map(([c, r]) => [c, Math.max(1, Math.min(9, r | 0))]);
      if (!clips.length) { toast('None of its clips exist here.'); break; }
      const name = uniqueName(String(s.name || 'imported').slice(0, 30), lib.states);
      customStates[name] = { mode: s.mode === 'shuffle' ? 'shuffle' : 'sequence', clips };
      saveStates(); rebuildLib(); ui.stateSel = name; player.playState(name); render();
      break;
    }
    case 'export-state': {
      const s = lib.states[ui.stateSel];
      download(new Blob([JSON.stringify({ format: 'massif-state', version: 1, name: ui.stateSel, ...s }, null, 2)], { type: 'application/json' }), `${ui.stateSel}.state.json`);
      break;
    }
    case 'delete-state': delete customStates[ui.stateSel]; saveStates(); rebuildLib(); ui.stateSel = 'idle'; player.playState('idle'); render(); break;
    case 'play-clip': player.playClip(ui.clipSel); render(); break;
    case 'new-clip': ui.composer = { name: uniqueName('My clip', lib.clips), steps: [{ clip: 'Join', face: null }, { clip: 'Happy', face: null }, { clip: 'Spin', face: 'joyful' }] }; render(); break;
    case 'dup-clip': {
      const def = customClips[ui.clipSel];
      ui.composer = { name: uniqueName(`${ui.clipSel} copy`, lib.clips), steps: def?.steps ? def.steps.map((s) => ({ ...s })) : [{ clip: BUILT_IN_CLIPS[ui.clipSel] ? ui.clipSel : 'Idle_A', face: null }] };
      render();
      break;
    }
    case 'comp-add': ui.composer.steps.push({ clip: 'Bounce', face: null }); render(); break;
    case 'comp-cancel': ui.composer = null; render(); break;
    case 'comp-preview': {
      const name = '__preview';
      lib.clips[name] = composeClip(ui.composer.steps, BUILT_IN_CLIPS);
      player.playClip(name);
      break;
    }
    case 'comp-save': {
      const comp = ui.composer;
      if (!comp.steps.length) { toast('Add a step first.'); break; }
      let name = (comp.name || 'My clip').trim().slice(0, 30);
      if (BUILT_IN_CLIPS[name]) name = uniqueName(name, lib.clips);
      customClips[name] = { steps: comp.steps.map((s) => ({ clip: s.clip, face: s.face || null })) };
      saveClips(); rebuildLib(); ui.clipSel = name; ui.composer = null; player.playClip(name); render();
      toast(`${name} saved. Export it from the Export tab.`);
      break;
    }
    case 'import-clip': {
      const f = await pickFile('.json,application/json');
      if (!f) break;
      const s = f.data;
      if (s?.format !== 'massif-clip' || !Array.isArray(s.steps)) { toast('Not a Massif .clip.json file.'); break; }
      const steps = s.steps.filter((x) => BUILT_IN_CLIPS[x?.clip]).map((x) => ({ clip: x.clip, face: FACES[x.face] ? x.face : null }));
      if (!steps.length) { toast('None of its steps exist here.'); break; }
      const name = uniqueName(String(s.name || 'Imported').slice(0, 30), lib.clips);
      customClips[name] = { steps };
      saveClips(); rebuildLib(); ui.clipSel = name; player.playClip(name); render();
      break;
    }
    case 'export-clip': {
      const def = customClips[ui.clipSel];
      const steps = def?.steps || [{ clip: ui.clipSel, face: null }];
      download(new Blob([JSON.stringify({ format: 'massif-clip', version: 1, name: ui.clipSel, steps }, null, 2)], { type: 'application/json' }), `${ui.clipSel}.clip.json`);
      break;
    }
    case 'delete-clip': delete customClips[ui.clipSel]; saveClips(); rebuildLib(); ui.clipSel = 'Idle_A'; player.playState('idle'); render(); break;
    case 'download-avatar':
      download(new Blob([JSON.stringify(toAvatarJson(current), null, 2)], { type: 'application/json' }), `${current.id}.avatar.json`);
      break;
    case 'export-anim': await exportAnimation(el); break;
    case 'photo': openPhoto(); break;
    case 'photo-exit': ui.photo = false; render(); break;
    case 'photo-take': await takePicture(el); break;
    case 'st-add':
      if (current.stickers.length >= 8) { toast('Eight stickers at most.'); break; }
      current.stickers.push(ST.normalize({ text: 'HI!', place: 'above', color: current.colors.base, entrance: 'pop', bubble: true }));
      ui.stickerSel = current.stickers.length - 1;
      saveStickers(); resetStickers(); render();
      break;
    case 'st-clear': current.stickers.length = 0; saveStickers(); render(); break;
    case 'st-replay': resetStickers(); break;
  }
}

function editSticker(change) {
  const s = current.stickers[ui.stickerSel];
  if (!s) return;
  current.stickers[ui.stickerSel] = ST.normalize({ ...s, ...change });
  saveStickers();
  // Typing keeps the field as it is; any other change shows the entrance again.
  if ('text' in change) return;
  resetStickers();
  render();
}

function uniqueId(base) {
  let id = base, n = 2;
  while (characters().some((c) => c.id === id)) id = `${base}-${n++}`;
  return id;
}
function uniqueName(base, taken) {
  let name = base, n = 2;
  while (taken[name]) name = `${base} ${n++}`;
  return name;
}

function editCharacter() {
  const builtIn = BUILT_IN.includes(current);
  const roles = [['base', 'Body'], ['light', 'Light facet'], ['mid', 'Middle facet'], ['shade', 'Shaded facet'], ['accent', 'Accent'], ['eyes', 'Eyes and mouth']];
  const draft = cloneCharacter(current);
  draft.tagline = current.tagline;
  const preview = () => `<div style="width:120px;margin:0 auto">${thumb(draft)}</div>`;
  dialog(`<h3>Edit ${esc(current.name)}</h3>
    ${builtIn ? '<p>Built-in mascots cannot be changed: saving makes a copy of your own.</p>' : ''}
    <div id="ed-prev">${preview()}</div>
    <div class="field" style="border:0"><label>Name</label><input class="text" id="ed-name" value="${esc(current.name)}${builtIn ? ' copy' : ''}"></div>
    ${roles.map(([r, l]) => `<div class="opt-row"><span>${l}</span><input type="color" data-role="${r}" value="${draft.colors[r]}"></div>`).join('')}
    <div class="opt-row"><span>Background</span><input type="color" data-role="background" value="${draft.background}"></div>
    <div class="btn-row">${!builtIn ? '<button class="btn plain" id="ed-del" type="button">Delete</button><span class="grow"></span>' : ''}<button class="btn" data-close type="button">Cancel</button><button class="btn" id="ed-save" type="button" style="background:var(--ink);color:#fff;border-color:var(--ink)">Save</button></div>`, (d) => {
    d.querySelectorAll('[data-role]').forEach((inp) => inp.addEventListener('input', () => {
      if (inp.dataset.role === 'background') draft.background = inp.value; else draft.colors[inp.dataset.role] = inp.value;
      $('#ed-prev', d).innerHTML = preview();
    }));
    $('#ed-save', d).addEventListener('click', () => {
      draft.name = ($('#ed-name', d).value || draft.name).trim().slice(0, 40);
      if (builtIn) {
        draft.id = uniqueId(draft.name.toLowerCase().replace(/[^a-z0-9]+/g, '-'));
        draft.tagline = `Your copy of ${current.name}.`;
        customChars.push(draft);
      } else {
        draft.id = current.id;
        customChars[customChars.indexOf(current)] = draft;
      }
      saveChars(); d.close(); select(draft);
    });
    $('#ed-del', d)?.addEventListener('click', () => {
      customChars.splice(customChars.indexOf(current), 1);
      saveChars(); d.close(); select(BUILT_IN[0]);
    });
  });
}

function newState() {
  const names = Object.keys(BUILT_IN_CLIPS);
  dialog(`<h3>New state</h3><p>A state plays its clips one after another, in order or shuffled, for as long as it lasts.</p>
    <div class="field" style="border:0"><label>Name</label><input class="text" id="st-name" value="${uniqueName('my-state', lib.states)}"></div>
    <div class="opt-row"><span>Order</span><select id="st-mode"><option value="sequence">In order</option><option value="shuffle">Shuffled</option></select></div>
    <div style="display:flex;flex-wrap:wrap;gap:4px;margin-top:10px">${[...names, ...Object.keys(customClips)].map((n) => `<label class="tag"><input type="checkbox" value="${esc(n)}" style="margin:0 4px 0 0">${esc(n)}</label>`).join('')}</div>
    <div class="btn-row"><button class="btn" data-close type="button">Cancel</button><button class="btn" id="st-save" type="button" style="background:var(--ink);color:#fff;border-color:var(--ink)">Create</button></div>`, (d) => {
    $('#st-save', d).addEventListener('click', () => {
      const clips = [...d.querySelectorAll('input[type=checkbox]:checked')].map((i) => [i.value, 1]);
      if (!clips.length) { toast('Choose at least one clip.'); return; }
      const name = uniqueName(($('#st-name', d).value || 'my-state').trim().slice(0, 30), BUILT_IN_STATES);
      customStates[name] = { mode: $('#st-mode', d).value, clips };
      saveStates(); rebuildLib(); ui.stateSel = name; player.playState(name); d.close(); render();
    });
  });
}

// ---------- Exports ----------

async function exportAnimation(btn) {
  const e = { ...ui.exp };
  const bar = $('#exp-progress');
  const fill = bar.firstElementChild;
  btn.disabled = true;
  bar.hidden = false;
  const progress = (u) => { fill.style.width = `${Math.round(u * 100)}%`; };
  const base = `${current.id}-${e.name}`.toLowerCase().replace(/[^a-z0-9-]+/g, '-');
  try {
    const list = X.frames(lib, { kind: e.kind, name: e.name, seconds: e.seconds, fps: e.format === 'svg' ? Math.min(e.fps, 30) : e.fps });
    if (e.format === 'svg') {
      download(new Blob([X.animatedSvg(current, list, { fps: Math.min(e.fps, 30), size: e.size, background: e.background })], { type: 'image/svg+xml' }), `${base}.svg`);
    } else {
      const alphaOk = e.format !== 'mp4';
      btn.textContent = 'Drawing the frames…';
      const images = await X.rasterFrames(current, list, { size: e.size, background: e.background, alphaOk, onProgress: (u) => progress(u * 0.5) });
      if (e.format === 'png') {
        btn.textContent = 'Packing the frames…';
        download(await X.pngSequence(images, base, (u) => progress(0.5 + u * 0.5)), `${base}-png.zip`);
      } else if (e.format === 'gif') {
        btn.textContent = 'Encoding the GIF…';
        await new Promise((r) => setTimeout(r, 30));
        download(X.gif(images, e.fps, e.background === 'none', (u) => progress(0.5 + u * 0.5)), `${base}.gif`);
      } else {
        btn.textContent = 'Recording the video…';
        download(await X.video(images, e.fps, e.format, (u) => progress(0.5 + u * 0.5)), `${base}.${e.format}`);
      }
    }
    progress(1);
  } catch (err) {
    toast(err.message || String(err));
  } finally {
    btn.disabled = false;
    btn.innerHTML = `${icon.down}Download`;
    setTimeout(() => { bar.hidden = true; fill.style.width = '0'; }, 800);
  }
}

async function takePicture() {
  const o = ui.photoOpts;
  const { pose, face } = stagePose();
  const st = current.stickers.length > 0;
  const half = (st ? 138 : 112) / o.zoom;
  const cy = st ? 82 : 100;
  const vb = `${100 - half} ${cy - half} ${half * 2} ${half * 2}`;
  const bg = o.background === 'none' ? 'none' : o.background === 'stage' ? X.STAGE_BG : o.color;
  const svg = svgDocument(current, pose, { face, uid: 'photo', size: o.size, viewBox: vb, background: bg, shadow: o.background !== 'none', t: 0.6, stickers: current.stickers, stickerOpts: { still: true } });
  const name = `${current.id}-${face}`;
  if (o.format === 'svg') download(new Blob([svg], { type: 'image/svg+xml' }), `${name}.svg`);
  else download(await X.svgToPng(svg, o.size), `${name}.png`);
}

// ---------- Start ----------

function fromHash() {
  const m = location.hash.match(/avatar=([A-Za-z0-9_-]+)/);
  if (!m) return;
  try {
    const json = decodeURIComponent(escape(atob(m[1].replace(/-/g, '+').replace(/_/g, '/'))));
    const c = fromAvatarJson(JSON.parse(json));
    const same = characters().find((x) => JSON.stringify(toAvatarJson(x)) === JSON.stringify(toAvatarJson(c)));
    if (same) { current = same; return; }
    c.id = uniqueId(c.id);
    c.tagline = 'A working copy from a link.';
    customChars.push(c);
    saveChars();
    current = c;
  } catch { toast('The avatar in the address could not be read.'); }
}

// Lets a script or a test drive the lab (?tab=export&state=happy).
function fromQuery() {
  const q = new URLSearchParams(location.search);
  const c = characters().find((x) => x.id === q.get('avatar'));
  if (c) current = c;
  if (VIEWS[q.get('tab')]) ui.tab = q.get('tab');
  if (lib.states[q.get('state')]) { player.playState(q.get('state')); ui.stateSel = q.get('state'); }
  if (lib.clips[q.get('clip')]) { player.playClip(q.get('clip')); ui.clipSel = q.get('clip'); }
  if (FACES[q.get('face')]) player.faceOverride = q.get('face');
  if (q.has('photo')) { ui.photo = true; if (FACES[q.get('face')]) ui.photoOpts.face = q.get('face'); }
}

ST.loadFont('fonts/fredoka.woff2');
fromHash();
fromQuery();
setAccent();
render();
requestAnimationFrame(frame);

window.massifLab = { lib, player, X, ST, get current() { return current; }, characters, ui, render };
