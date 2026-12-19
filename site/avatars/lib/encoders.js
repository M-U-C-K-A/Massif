// Small encoders written for the lab, so that it needs no library:
// an animated GIF (median-cut palette, LZW) and a ZIP archive (stored).

class Bytes {
  constructor(n = 1 << 16) { this.buf = new Uint8Array(n); this.len = 0; }
  grow(n) {
    if (this.len + n <= this.buf.length) return;
    let size = this.buf.length * 2;
    while (size < this.len + n) size *= 2;
    const b = new Uint8Array(size);
    b.set(this.buf.subarray(0, this.len));
    this.buf = b;
  }
  byte(v) { this.grow(1); this.buf[this.len++] = v & 255; }
  u16(v) { this.byte(v); this.byte(v >> 8); }
  u32(v) { this.u16(v & 0xffff); this.u16(v >>> 16); }
  bytes(a) { this.grow(a.length); this.buf.set(a, this.len); this.len += a.length; }
  str(s) { for (let i = 0; i < s.length; i++) this.byte(s.charCodeAt(i)); }
  done() { return this.buf.slice(0, this.len); }
}

// ---------- GIF ----------

function buildPalette(frames, max) {
  // A histogram of 5-bit colours over a sample of the opaque pixels, then median cut.
  const hist = new Uint32Array(32768);
  for (const f of frames) {
    const d = f.data;
    const step = Math.max(1, Math.floor(d.length / 4 / 60000)) * 4;
    for (let i = 0; i < d.length; i += step) {
      if (d[i + 3] < 128) continue;
      hist[((d[i] >> 3) << 10) | ((d[i + 1] >> 3) << 5) | (d[i + 2] >> 3)]++;
    }
  }
  const colors = [];
  for (let k = 0; k < 32768; k++) if (hist[k]) colors.push(k);
  if (!colors.length) return [[0, 0, 0]];
  const ch = (k, c) => (c === 0 ? k >> 10 : c === 1 ? (k >> 5) & 31 : k & 31);
  let boxes = [colors];
  while (boxes.length < max) {
    let bi = -1, best = 0, bc = 0;
    boxes.forEach((b, i) => {
      if (b.length < 2) return;
      for (let c = 0; c < 3; c++) {
        let lo = 31, hi = 0;
        for (const k of b) { const v = ch(k, c); if (v < lo) lo = v; if (v > hi) hi = v; }
        let w = 0;
        for (const k of b) w += hist[k];
        const score = (hi - lo) * Math.sqrt(w);
        if (score > best) { best = score; bi = i; bc = c; }
      }
    });
    if (bi < 0) break;
    const b = boxes[bi].sort((x, y) => ch(x, bc) - ch(y, bc));
    let total = 0;
    for (const k of b) total += hist[k];
    let acc = 0, cut = 1;
    for (let i = 0; i < b.length - 1; i++) { acc += hist[b[i]]; if (acc >= total / 2) { cut = i + 1; break; } }
    boxes.splice(bi, 1, b.slice(0, cut), b.slice(cut));
  }
  return boxes.map((b) => {
    let r = 0, g = 0, bl = 0, w = 0;
    for (const k of b) { const n = hist[k]; r += ((k >> 10) << 3 | 4) * n; g += (((k >> 5) & 31) << 3 | 4) * n; bl += ((k & 31) << 3 | 4) * n; w += n; }
    return [Math.round(r / w), Math.round(g / w), Math.round(bl / w)];
  });
}

function lzw(indices, out) {
  const MIN = 8, CLEAR = 256, EOI = 257;
  const codes = new Int32Array(1 << 20);
  const stamp = new Int32Array(1 << 20);
  let gen = 1, size = MIN + 1, next = EOI + 1;
  let cur = 0, bits = 0;
  const block = new Bytes(4096);
  const emit = (code) => {
    cur |= code << bits;
    bits += size;
    while (bits >= 8) { block.byte(cur & 255); cur >>>= 8; bits -= 8; }
  };
  emit(CLEAR);
  let prefix = indices[0];
  for (let i = 1; i < indices.length; i++) {
    const k = indices[i];
    const key = (prefix << 8) | k;
    if (stamp[key] === gen) { prefix = codes[key]; continue; }
    emit(prefix);
    if (next < 4096) {
      stamp[key] = gen; codes[key] = next++;
      if (next > (1 << size) && size < 12) size++;
    } else {
      emit(CLEAR);
      gen++; size = MIN + 1; next = EOI + 1;
    }
    prefix = k;
  }
  emit(prefix);
  emit(EOI);
  if (bits > 0) block.byte(cur & 255);
  out.byte(MIN);
  const data = block.done();
  for (let i = 0; i < data.length; i += 255) {
    const n = Math.min(255, data.length - i);
    out.byte(n);
    out.bytes(data.subarray(i, i + n));
  }
  out.byte(0);
}

// frames: ImageData list of one size, shown `fps` times a second: GIF delays are
// in hundredths, so they alternate (3, 3, 4…) to keep the clip's length.
export function encodeGif(frames, { fps = 25, transparent = false, onProgress } = {}) {
  const w = frames[0].width, h = frames[0].height;
  const palette = buildPalette(frames, transparent ? 255 : 256);
  const TI = palette.length; // the transparent index, past the colours
  while (palette.length < 256) palette.push([0, 0, 0]);
  const out = new Bytes(w * h * frames.length / 4 + 1024);
  out.str('GIF89a');
  out.u16(w); out.u16(h);
  out.byte(0xf7); out.byte(0); out.byte(0);
  for (const [r, g, b] of palette) { out.byte(r); out.byte(g); out.byte(b); }
  out.byte(0x21); out.byte(0xff); out.byte(11); out.str('NETSCAPE2.0'); out.byte(3); out.byte(1); out.u16(0); out.byte(0);
  const cache = new Int16Array(32768).fill(-1);
  const nearest = (r, g, b) => {
    const key = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
    let idx = cache[key];
    if (idx >= 0) return idx;
    let best = 1e9;
    for (let i = 0; i < TI; i++) {
      const p = palette[i];
      const d = (p[0] - r) ** 2 * 2 + (p[1] - g) ** 2 * 4 + (p[2] - b) ** 2 * 3;
      if (d < best) { best = d; idx = i; }
    }
    cache[key] = idx;
    return idx;
  };
  const indices = new Uint8Array(w * h);
  frames.forEach((f, n) => {
    const d = f.data;
    for (let i = 0, p = 0; p < indices.length; i += 4, p++) {
      indices[p] = transparent && d[i + 3] < 128 ? TI : nearest(d[i], d[i + 1], d[i + 2]);
    }
    out.byte(0x21); out.byte(0xf9); out.byte(4);
    out.byte(transparent ? (2 << 2) | 1 : 1 << 2);
    out.u16(Math.max(2, Math.round(((n + 1) * 100) / fps) - Math.round((n * 100) / fps))); out.byte(transparent ? TI : 0); out.byte(0);
    out.byte(0x2c); out.u16(0); out.u16(0); out.u16(w); out.u16(h); out.byte(0);
    lzw(indices, out);
    if (onProgress) onProgress((n + 1) / frames.length);
  });
  out.byte(0x3b);
  return out.done();
}

// ---------- ZIP ----------

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(a) {
  let c = 0xffffffff;
  for (let i = 0; i < a.length; i++) c = CRC[(c ^ a[i]) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

// files: [{ name, data: Uint8Array }]
export function zip(files) {
  const out = new Bytes(files.reduce((s, f) => s + f.data.length + 80, 1024));
  const d = new Date();
  const time = (d.getHours() << 11) | (d.getMinutes() << 5) | (d.getSeconds() >> 1);
  const date = ((d.getFullYear() - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate();
  const central = [];
  for (const f of files) {
    const name = new TextEncoder().encode(f.name);
    const crc = crc32(f.data);
    const offset = out.len;
    out.u32(0x04034b50); out.u16(20); out.u16(0x0800); out.u16(0); out.u16(time); out.u16(date);
    out.u32(crc); out.u32(f.data.length); out.u32(f.data.length); out.u16(name.length); out.u16(0);
    out.bytes(name); out.bytes(f.data);
    central.push({ name, crc, size: f.data.length, offset });
  }
  const start = out.len;
  for (const c of central) {
    out.u32(0x02014b50); out.u16(20); out.u16(20); out.u16(0x0800); out.u16(0); out.u16(time); out.u16(date);
    out.u32(c.crc); out.u32(c.size); out.u32(c.size); out.u16(c.name.length); out.u16(0); out.u16(0); out.u16(0); out.u16(0); out.u32(0); out.u32(c.offset);
    out.bytes(c.name);
  }
  const size = out.len - start;
  out.u32(0x06054b50); out.u16(0); out.u16(0); out.u16(central.length); out.u16(central.length); out.u32(size); out.u32(start); out.u16(0);
  return out.done();
}
