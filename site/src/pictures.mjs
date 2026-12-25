// The site's pictures (src/pictures), each in several widths as
// <name>-<width>.avif, with one <name>.webp for browsers without AVIF.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), 'pictures');
const files = fs.existsSync(dir) ? fs.readdirSync(dir) : [];

// `ratio` is the picture's own, so that the page never jumps as it loads.
export function picture(url, name, alt, { ratio = [16, 9], sizes = '100vw', eager = false, cls = '', phone = '', phoneRatio = ratio } = {}) {
  const src = (f) => url(`/assets/pictures/${f}`);
  const widthsOf = (n) => {
    const found = files.map((f) => f.match(new RegExp(`^${n}-(\\d+)\\.avif$`))?.[1]).filter(Boolean).map(Number).sort((a, b) => a - b);
    if (!found.length) throw new Error(`src/pictures has no ${n}`);
    return found;
  };
  const set = (n) => widthsOf(n).map((x) => `${src(`${n}-${x}.avif`)} ${x}w`).join(', ');
  const widths = widthsOf(name);
  const w = widths.at(-1);
  // `phone`: another framing of it for narrow screens.
  const narrow = phone ? `<source media="(max-width: 700px)" type="image/avif" srcset="${set(phone)}" sizes="100vw" width="${phoneRatio[0]}" height="${phoneRatio[1]}">` : '';
  return `<picture>${narrow}<source type="image/avif" srcset="${set(name)}" sizes="${sizes}"><img${cls ? ` class="${cls}"` : ''} src="${src(`${name}.webp`)}" alt="${alt}" width="${w}" height="${Math.round((w * ratio[1]) / ratio[0])}" ${eager ? 'fetchpriority="high"' : 'loading="lazy"'} decoding="async"></picture>`;
}
