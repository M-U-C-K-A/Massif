// The home page: Massif itself, then its three sides, each in its colour with
// its mascot: the Terrain Generator (green), painting the World (blue) and
// the Render (purple). What is not released yet stands apart, and says so.
import { picture } from './pictures.mjs';
import { mascot } from './mascots.mjs';

const styles = [
  ['natural', 'Natural'],
  ['comic', 'Comic'],
  ['neon', 'Neon'],
  ['old-map', 'Old Map'],
  ['paper-cut', 'Paper Cut'],
  ['ukiyo-e', 'Ukiyo-e'],
];

export function home({ url, esc, REPO, config, latest, files }) {
  const pic = (name, alt, opts) => picture(url, name, alt, opts);
  const stage = '(min-width: 1320px) 830px, (min-width: 1001px) 64vw, calc(100vw - 32px)';
  const link = (route, text) => `<a class="text-link" href="${url(route)}">${text}</a>`;
  const point = (title, text, more) => `<div><h3>${title}</h3><p>${text}</p>${more}</div>`;
  // The pictures of a section, one at a time: a strip that scrolls sideways,
  // to which main.js adds a button for each picture and the arrows. `whole`
  // keeps all of a picture that is not as wide as the strip.
  const slide = (name, label, alt, caption = '', { whole = false, ...opts } = {}) => `<figure class="slide${whole ? ' whole' : ''}" data-label="${label}">${pic(name, alt, { sizes: stage, ...opts })}${caption ? `<figcaption>${caption}</figcaption>` : ''}</figure>`;
  const carousel = (label, slides) => `<div class="carousel" role="group" aria-roledescription="carousel" aria-label="${label}"><div class="strip" tabindex="0">${slides.join('')}</div></div>`;
  const file = (id) => files.find((f) => f.id === id);
  const direct = [['windows', 'Windows', file('windows')], ['macos', 'macOS', file('macos')], ['linux', 'Linux', file('appimage') || file('linux')]];
  // main.js names the visitor's system on the button and links its file.
  const download = (cls = '') => `<a class="pill pill-solid big ${cls}" href="${url('/download/')}" data-download${direct.map(([id, , f]) => (f ? ` data-${id}="${esc(f.url)}"` : '')).join('')}>Download Massif</a>`;

  return `
<section class="hero" aria-labelledby="hero-title">
  <div class="hero-picture">${pic('hero', 'A medieval village on the shore of a lake, a pine forest behind it and snowy mountains above, built and rendered in Massif.', { eager: true, ratio: [32, 15], phone: 'hero-phone', phoneRatio: [1, 1] })}</div>
  <div class="hero-copy">
    <h1 id="hero-title">Build whole Minecraft worlds.</h1>
    <p>Massif is a free map editor for Java Edition. Generate the mountains, paint the land, place the villages, then play it.</p>
    <div class="cta">${download()}<a class="pill pill-ghost big" href="#features">See what it does</a></div>
    <p class="fine">${latest ? `Version ${esc(latest.version)} for` : 'For'} Windows, macOS and Linux. Open source.</p>
  </div>
</section>

<nav class="sides" id="features" aria-labelledby="features-title">
  <h2 class="sr" id="features-title">The three sides of Massif</h2>
  <a class="side-tile tone-green" href="#generate">${mascot('green')}<span><strong>Generate</strong> the land from a graph of nodes</span></a>
  <a class="side-tile tone-blue" href="#paint">${mascot('blue')}<span><strong>Paint</strong> it by hand, in 2D and in 3D</span></a>
  <a class="side-tile tone-purple" href="#render">${mascot('purple')}<span><strong>Render</strong> it under a real sky</span></a>
</nav>

<section class="universe tone-green" id="generate" aria-labelledby="generate-title">
  <div class="wrap">
    <header>
      <h2 id="generate-title">Grow a whole landscape from a graph.</h2>
      <p class="lede">Lay out a range or a canyon, erode it, let the rivers find their valleys. Change one number and watch the whole land follow.</p>
    </header>
    <div class="show">
    ${carousel('The Terrain Generator and three of its graphs', [
      slide('generator', 'Generator', 'The Terrain Generator: red canyons in the viewer, and below them the five nodes that build them.', '', { whole: true, ratio: [892, 692], phone: 'generator-phone', phoneRatio: [630, 638] }),
      slide('example-alpine', 'Alpine Massif', 'Sharp snowy ridges above green valleys.'),
      slide('example-dunes', 'Dunes and Mesas', 'Sand dunes around flat-topped mesas.'),
      slide('example-coast', 'Coastal Continent', 'A green mountain coast, its rivers running to the sea.'),
    ])}
    <div class="points">
      ${point('Real landforms', 'Alpine ranges, canyons, volcanoes, fjords, dunes and islands are nodes you wire together.', link('/guide/terrain-graphs/', 'Terrain graphs'))}
      ${point('Erosion and rivers', 'Water carves the slopes and gathers in the valleys, and the same graph lays the snow, the soil and the biomes.', link('/guide/terrain-graphs/the-generator-graph/', 'How a graph works'))}
      ${point('Yours to rework', 'Apply the graph to your map and carry on by hand. Every step can be undone.', link('/guide/terrain-graphs/live-and-apply/', 'Live and Apply'))}
    </div>
    </div>
    <p class="note">The three landscapes are example graphs that come with Massif. The Terrain Generator is marked experimental in the app.</p>
  </div>
</section>

<section class="universe tone-blue" id="paint" aria-labelledby="paint-title">
  <div class="wrap">
    <header>
      <h2 id="paint-title">Then every hill is yours.</h2>
      <p class="lede">Brushes for the ground, the forests, the biomes and the water. If you know WorldPainter, your hands already know the controls.</p>
    </header>
    <div class="show">
    ${carousel('Painting, sculpting and villages', [
      slide('paint', 'Paint', 'The map from above in Massif: a river being laid from a spring down to the lake, a village on its shore, snowy mountains to the north.', '<strong>Paint from above.</strong> A river laid from its spring down to the lake.', { ratio: [16, 10], phone: 'paint-phone', phoneRatio: [1, 1] }),
      slide('sculpt', 'Sculpt in 3D', 'The lake and its village in the 3D Sculpt workspace, a brush over the meadow.', '<strong>Sculpt in 3D.</strong> Push the rock, hollow it out, then walk it at player height.', { ratio: [16, 10] }),
      slide('village', 'Villages', 'Timber-framed houses and a watchtower beside the lake.', '<strong>Place villages.</strong> Medieval and Japanese ones come with Massif. You can add your own buildings.', { ratio: [16, 10] }),
    ])}
    <div class="points">
      ${point('Rivers', 'Click a spring. The water finds its own way down to the sea and digs its bed.', link('/guide/rivers/', 'Rivers'))}
      ${point('Forests', 'Trees painted as layers, from the packs that come with Massif or from your own schematics.', link('/guide/layers/', 'Layers'))}
      ${point('Paths', 'Ten styles of path, graded into the slope and bridged over the water.', link('/guide/paths/', 'Paths'))}
    </div>
    </div>
  </div>
</section>

<section class="universe tone-purple" id="render" aria-labelledby="render-title">
  <div class="wrap">
    <header>
      <h2 id="render-title">Take the picture before you export.</h2>
      <p class="lede">The Render traces the light of the sun, the sky and every lantern over your map, with the game’s own textures. The picture at the top of this page comes from it too. Its land grew from a graph, its village from the generator, and a script finished the lake, the meadows and the trees.</p>
    </header>
    <div class="show">
    ${carousel('One view in six styles of the Render', styles.map(([id, name]) => slide(`style-${id}`, name, `A Japanese village at dusk under a snowy mountain, its lanterns lit, in the ${name} style.`)))}
    <div class="points">
      ${point('Any hour, any weather', 'Set the sun, the haze and the clouds, and see the frame clean up as you look at it.', link('/guide/render/', 'The Render'))}
      ${point('Stills and films', 'Save a 4K picture, or fly the camera along a path and save every frame, or a video on a Mac.', link('/guide/render/', 'Camera and timeline'))}
      ${point('Drawn, not only lit', 'Five styles redraw the scene as a comic, a print or an old map.', link('/guide/render/', 'Styles'))}
    </div>
    </div>
    <p class="note">The Render is in beta. It runs on your own graphics card.</p>
  </div>
</section>

<section class="plain" aria-labelledby="fits-title">
  <div class="wrap">
    <h2 id="fits-title">It works with what you already have.</h2>
    <dl class="facts">
      <div><dt>WorldPainter worlds</dt><dd>Open a <code>.world</code> file as it is, and use your WorldPainter brushes. No Java needed. <a href="${url('/guide/en/coming-from-worldpainter/')}">Coming from WorldPainter</a></dd></div>
      <div><dt>Minecraft saves</dt><dd>Import a map from the game, or export to Java Edition from 1.7.10 to 26.4.1. <a href="${url('/guide/en/import-minecraft/')}">Importing a save</a></dd></div>
      <div><dt>Mods</dt><dd>Paint with the blocks of the mods you have installed. Massif reads them from your own game.</dd></div>
      <div><dt>The Workshop</dt><dd>Trees, brushes, buildings and palettes made by others, installed from inside the app.</dd></div>
      <div><dt>Large maps</dt><dd>Up to 65,536 blocks wide, edited on an ordinary computer.</dd></div>
      <div><dt>Your scripts</dt><dd>Write a graph as text, script the map in Lua, or run Massif from the command line.</dd></div>
    </dl>
  </div>
</section>

<section class="coming" aria-labelledby="coming-title">
  <div class="wrap">
    <header>
      <p class="stamp">In development</p>
      <h2 id="coming-title">Not in Massif yet.</h2>
      <p class="lede">These pictures come from the versions we are working on. They may change before you can use them.</p>
    </header>
    ${carousel('What we are working on', [
      slide('soon-arch', '3D rock shapes', 'A great arch of red rock standing in a desert.', '<strong>3D rock shapes.</strong> Arches, cliffs and stone pillars you place and pull.'),
      slide('soon-cave', 'Caves', 'Light falling through the roof of a red cave.', '<strong>Caves.</strong> Chambers and galleries carved with the same tool.'),
      slide('soon-city', 'Cities', 'A walled city under a citadel, on a cape above the sea.', '<strong>Cities.</strong> Walls, streets and houses laid over the relief. <small>Blocks and textures: Conquest Reforged</small>'),
    ])}
  </div>
</section>

<section class="closing" aria-labelledby="start-title">
  <div class="wrap">
    ${mascot('orange', { face: 'happy' })}
    <div>
      <h2 id="start-title">Free, and open to everyone.</h2>
      <p>Massif is open source under the GPL. No account, no paid version.</p>
      <div class="direct">${direct.map(([id, name, f]) => `<a class="pill big" href="${f ? esc(f.url) : url(`/download/#${id}`)}">${name}</a>`).join('')}</div>
      <p class="join"><a href="${esc(config.discord)}" rel="noopener">Join the Discord</a><a href="${REPO}" rel="noopener">Read the code</a><a href="${url('/guide/getting-started/')}">Make a first map</a></p>
    </div>
  </div>
</section>`;
}
