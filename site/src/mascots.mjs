// The four mascots, drawn into the pages as vectors by the Avatar Lab's own
// code (avatars/lib). main.js imports the same code to make them blink and
// look at the pointer.
import { BUILT_IN } from '../avatars/lib/characters.js';
import { avatarMarkup, REST } from '../avatars/lib/render.js';

// By tone: the colour a page or a section goes by, and whose it is.
const who = { orange: 'communication', green: 'terrain', blue: 'world', purple: 'render' };
let n = 0;

// Cropped at the feet, so that a mascot stands on whatever is under it.
export function mascot(tone, { face = 'neutral', cls = '', still = false } = {}) {
  const c = BUILT_IN.find((b) => b.id === who[tone]);
  const uid = `m${++n}`;
  return `<svg class="mascot ${cls}" viewBox="0 0 200 178" aria-hidden="true" focusable="false"${still ? '' : ` data-mascot="${c.id}" data-face="${face}" data-uid="${uid}"`}>${avatarMarkup(c, REST, { face, uid })}</svg>`;
}
