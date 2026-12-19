# Massif Avatar Lab guide

The Avatar Lab animates Massif's four mascots, one for each workspace: Communication, Render, Terrain and World. Everything runs in the browser: nothing is uploaded, and your own avatars, clips and states stay in this browser's storage.

## The stage and the player

The avatar plays a **state** on the stage. The bar under the panel names the state and the clip it plays (`idle → Idle_B`), the time in the clip, and has:

- **Play / pause** and **stop**;
- the **face picker**: Auto lets each clip choose its faces, any other face stays on whatever plays;
- **nod**, **bounce** and **spin**, played once on top of what the avatar does.

Drag the avatar on the stage to pose it by hand: it pauses and follows your hand, and the bar says *posed by hand*. Play makes it go on.

## Tabs

- **Avatar**: choose a mascot; double-click one, or click Edit, to change its colours (a built-in mascot is copied first). **+** adds a copy of the current one. **Draft** puts a working copy in the address, to share a link or give it to an agent. The character sheet shows it from every side; the faces below are clickable.
- **Pose**: the head's rotation on three axes, its position and its zoom. Labels marked ↔ can be scrubbed. *Follows the pointer* turns the head to your pointer.
- **States**: what a state plays, in order or shuffled, and the timeline of the clip playing. New state makes one from any clips; states go in and out as `.state.json`.
- **Clips**: every clip, the states that use it, and its keyframes. **New clip** combines clips one after another, each with its own faces or a face you choose; clips go in and out as `.clip.json`.
- **Faces**: the 13 faces, and the chosen one from every side, small, blinking and coming in under a blink.
- **Stickers**: big rounded words that come in with the mascot, like a chat sticker. Pick one of the mascot's presets or add your own text, then choose where it goes (above, behind, left or right of the mascot), how it comes in (pop, bounce, type on or wiggle), after how long, its size, its colour and a speech bubble. Drag a sticker on the stage to put it anywhere. Up to eight per avatar.
- **Export**: the character as `.avatar.json`, an animation, and Photo Mode.

## Exports

| Format | Transparency | For |
| --- | --- | --- |
| Animated SVG | yes | web pages, any size (`<img src="…svg">`) |
| WebM (VP9) | yes, alpha channel | OBS, DaVinci Resolve, Premiere, web video |
| MP4 (H.264) | no: the background becomes the character's colour | anything that plays video; needs Chrome 126+, Edge or Safari |
| GIF | hard-edged | Discord, forums |
| PNG sequence (ZIP) | yes | any video editor |

Stickers come with every export, their entrance timed from the start of the clip or state. The lettering is Fredoka (SIL Open Font License, `fonts/OFL.txt`), embedded in exported SVG files.

Photo Mode saves a still as PNG (512 to 2048 px) or SVG, with a transparent, solid, gradient or random background.

Videos are recorded in real time, so a 10-second state takes about 10 seconds to save.

## The `.avatar.json` format

```json
{
  "format": "massif-avatar",
  "version": 1,
  "id": "communication",
  "name": "Communication",
  "background": "#35251E",
  "colors": { "base": "#FF8946", "shade": "#E66736", "mid": "#F07A3E", "light": "#FFC07D", "accent": "#FFE3C2", "eyes": "#211E1B" },
  "body": "M34 146 Q31 142 … Z",
  "facets": [{ "role": "shade", "d": "M116 26 … Z" }],
  "extra": { "role": "base", "d": "M154 45 … Z", "pivot": [155, 47], "motion": "wave", "inside": false },
  "eyes": { "left": [81, 102], "right": [108, 97], "w": 16, "h": 27, "rot": 13 },
  "stickers": [{ "text": "SUP?", "place": "above", "color": "#FF8946", "entrance": "pop", "delay": 0, "size": "m", "bubble": true }]
}
```

- Shapes are plain SVG paths in a 200 × 200 box, the feet near y 172.
- `facets` are drawn inside the body with the colour of their `role`.
- `extra` is an optional part that moves by itself: `wave` turns it round its pivot, `twinkle` makes it pulse; `inside` keeps it within the body.
- `stickers` (optional): `place` is above, behind, left, right or custom with `x` and `y`; `entrance` is pop, bounce, type or wiggle; `size` is s, m or l.
- `eyes` are the centres of the two eyes, their size and their tilt in degrees. Faces are drawn on them, and the mouth sits under them.

A `.clip.json` is `{ "format": "massif-clip", "version": 1, "name": "…", "steps": [{ "clip": "Jump", "face": "joyful" }] }`, a `.state.json` is `{ "format": "massif-state", "version": 1, "name": "…", "mode": "shuffle" | "sequence", "clips": [["Idle_A", 1]] }`.

## Using the mascots

The mascots are Massif's. Use them freely in your videos, thumbnails, maps and posts about your work with Massif.

## Welcome stickers

`welcome/` holds twelve animated stickers for the Discord bot's welcome messages: each mascot with a short greeting (HEY!, SUP?, WELCOME!, HI!, YO!, HELLO THERE, HELLO!), as a transparent GIF and an animated WebP of 320 × 320, each under 512 KB. `welcome/welcome.json` lists them with their mascot and text. `node site/avatars/welcome/make.mjs` draws them again with the lab itself (it needs Google Chrome, Python 3 and `img2webp`).
