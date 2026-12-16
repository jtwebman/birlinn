import { faGithub, faApple, faAndroid, faLinux, faWindows, faRust } from '@fortawesome/free-brands-svg-icons'

export const repo = 'https://github.com/jtwebman/birlinn'
export const docs = [
  ['', 'Getting started', 'content/start.md'],
  ['cli', 'Command line', '../cli/README.md'],
  ['concepts', 'How apps work', 'content/concepts.md'],
  ['ui', 'Rune UI and the Rust core', '../docs/ui.md'],
  ['platforms', 'Platform support', 'content/platforms.md'],
  ['plugins', 'Public plugins', '../docs/plugins.md'],
  ['native', 'Native providers', '../native/README.md'],
  ['grid', 'Virtual lists and grids', 'content/grid.md'],
  ['rendering', 'Choosing a renderer', '../docs/rendering.md'],
  ['rune', 'Rune integration', '../rune/README.md'],
  ['lab', 'Birlinn Lab', '../lab/README.md'],
  ['benchmarks', 'Accessibility and performance', '../lab/benchmarks.md'],
  ['comparison', 'Reading list comparison', '../benchmarks/README.md'],
]
export const escape = (s) =>
  s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;')
function brand(item) {
  const [w, h, , , d] = item.icon
  return `<svg aria-hidden="true" viewBox="0 0 ${w} ${h}" fill="currentColor"><path d="${d}"/></svg>`
}
const line = (d) =>
  `<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`
export const icons = {
  git: brand(faGithub),
  search: line('<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>'),
  globe: line(
    '<circle cx="12" cy="12" r="10"/><ellipse cx="12" cy="12" rx="4" ry="10"/><path d="M2 12h20"/>',
  ),
  play: line('<path d="M6 4v16l14-8z"/>'),
  download: line('<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>'),
  stop: line('<path stroke-width="3.4" d="M8 5v14M16 5v14"/>'),
  copy: line(
    '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M15 5V4a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v10q0 1 1 1h1"/>',
  ),
  book: line('<path d="M12 6C8 3 5 4 2 4v15c4-1 7 0 10 2 3-2 6-3 10-2V4c-3 0-6-1-10 2v15"/>'),
  menu: line('<path d="M3 6h18M3 12h18M3 18h18"/>'),
  phone: line('<rect x="5" y="2" width="14" height="20" rx="3"/><path d="M10 18h4"/>'),
  close: line('<path d="M5 5l14 14M5 19 19 5"/>'),
}
const mark = `<a class="mark" href="/" aria-label="Birlinn home"><img src="/assets/birlinn.svg" width="42" height="42" alt="">Birlinn</a>`
export function layout(path, title, description, main) {
  const nav = [
    ['/docs/', 'Docs'],
    ['/examples/', 'Examples'],
    ['/downloads/', 'Downloads'],
    ['/docs/platforms/', 'Platforms'],
    ['/roadmap/', 'Roadmap'],
  ]
  const head = nav
    .map(
      ([href, name]) =>
        `<a href="${href}" ${path === href || (href === '/docs/' && path.startsWith(href) && path !== '/docs/platforms/') ? 'aria-current="page"' : ''}>${name}</a>`,
    )
    .join('')
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(description)}">
<meta name="theme-color" content="#f8faf5">
${path === '404' ? '<meta name="robots" content="noindex">' : `<link rel="canonical" href="https://birlinn.dev${path}">`}
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(description)}">
<meta property="og:image" content="https://birlinn.dev/birlinn-card.jpg">
<meta name="twitter:card" content="summary_large_image">
<meta property="og:image:alt" content="Birlinn, a Scottish galley with an ivory sail and a tartan flag on a Highland loch">
<link rel="icon" type="image/png" href="/assets/birlinn.png">
<link rel="preload" href="/assets/inter.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/style.css">
<script type="module" src="/assets/main.js"></script>
</head>
<body class="${path === '/' ? 'front' : 'inside'}">
<a class="skip" href="#content">Skip to content</a>
<header class="masthead"><div class="wrap bar">${mark}
<nav id="nav" aria-label="Main">${head}</nav>
<button class="search" aria-label="Search documentation" aria-haspopup="dialog">${icons.search}<span>Search docs</span><kbd>/</kbd></button>
<a class="github" href="${repo}" aria-label="Birlinn on GitHub">${icons.git} <span>GitHub</span></a>
<button id="menu" aria-label="Navigation menu" aria-controls="nav" aria-expanded="false">${icons.menu}</button>
</div></header>
${main}
<footer><div class="wrap foot">${mark}<span>© 2026 JT Turner</span>
<nav aria-label="Footer"><a href="${repo}">${icons.git} GitHub</a><a href="/privacy/">Privacy policy</a><a href="/terms/">Terms of service</a><a href="/credits/">Credits</a><a href="mailto:support@birlinn.dev">Support</a></nav>
</div></footer>
<dialog id="finder" aria-label="Search documentation"><div class="query">${icons.search}
<input autocomplete="off" type="search" id="query" aria-label="Search documentation" placeholder="Search documentation" autofocus>
<button type="button" aria-label="Close search">${icons.close}</button></div>
<div id="matches" aria-live="polite"></div></dialog>
</body></html>`
}
export function home(snippet) {
  const platforms = [
    ['Android', brand(faAndroid)],
    ['iOS', icons.phone],
    ['macOS', brand(faApple)],
    ['Windows', brand(faWindows)],
    ['Linux', brand(faLinux)],
    ['Web', icons.globe],
  ]
  const examples = [
    [
      'Services',
      'Define the operation once. Choose a provider for each build, including a local replacement for a third-party service.',
      'concepts',
      `use birlinn::Service;

pub struct NoteV1;

impl Service for NoteV1 {
    type Request = Note;
    type Response = Option<String>;
    type Error = std::io::Error;
}`,
    ],
    [
      'Plugins',
      'Give your own code and external packages the same public contracts. Resolve versions and dependencies before startup.',
      'plugins',
      `use birlinn::plugins::Registry;

let mut registry = Registry::new();
registry.register(lab_storage::plugin(directory));
registry.require::<NoteV1>();

let services = registry.start()?;
let note = services.get::<NoteV1>().unwrap();
let text = note.call(Note::Read)?;`,
    ],
    [
      'Virtual grids',
      'Fit columns to the window and build only the rows near the viewport. Use a cursor to request more items as you scroll.',
      'grid',
      `use birlinn::grid::VirtualGrid;

// Width, minimum cell, gap, item count.
let grid = VirtualGrid::auto_fill(
    700., 160., 12., 10_000
);

assert_eq!(grid.columns(), 4);
assert_eq!(grid.row(1), 4..8);`,
    ],
  ]
  return `<main id="content">
<section class="hero">
<div class="art" role="img" aria-label="A Scottish galley with an ivory sail and a MacKay tartan flag crosses a loch at sunrise."><canvas id="sea" aria-hidden="true"></canvas></div>
<div class="wrap lead">
<div class="intro">
<div class="eyebrow">${brand(faRust)} Rust framework · v0.1 alpha</div>
<h1>One codebase.<br><em>Every shore.</em></h1>
<p>Write one Rust app across platforms with Rune UI, or share Rust logic behind your own interface.</p>
<div class="actions"><a class="button" href="/docs/">${icons.book}Get started</a><a class="button secondary" href="/examples/">${icons.play}Try in browser</a></div>
</div>
</div>
<button hidden id="motion" aria-label="Pause animation">${icons.stop}${icons.play}</button>
<nav class="platforms" aria-label="Explore platform support"><div class="wrap">
${platforms.map(([name, icon]) => `<a href="/docs/platforms/#${name.toLowerCase()}">${icon}${name}</a>`).join('')}
</div></nav>
</section>
<section class="wrap under">
<div class="explain"><div class="eyebrow">Inside Birlinn</div>
<h2>Shared Rust. <br>Native capabilities.</h2>
<div class="tabs" role="group" aria-label="Choose a code example">${examples.map(([name], i) => `<button data-example="${i}" aria-pressed="${i === 0}">${name}</button>`).join('')}</div>
${examples.map(([name, text, path], i) => `<div data-about="${i}" ${i ? 'hidden' : ''}><p>${text}</p><a href="/docs/${path}/">Read the ${name.toLowerCase()} guide</a></div>`).join('')}
</div>
<div class="showcase">${examples.map(([, , , code], i) => `<div data-code="${i}" ${i ? 'hidden' : ''}>${snippet(code)}</div>`).join('')}</div>
</section>
<section class="band"><div class="wrap more"><div><div class="eyebrow">v0.1 alpha · MIT</div>
<h2>Test it in Birlinn Lab.</h2><p>Try keyboard navigation, right-to-left layouts, optional device access and a 10,000-item grid in one small app.</p></div>
<a class="button" href="/downloads/">${icons.download}Download Lab</a></div></section>
</main>`
}
export function downloads(tag, snippet) {
  const files = `${repo}/releases/download/${tag}`
  const desktop = [
    ['Windows', faWindows, 'x64 · ZIP', 'windows-x64.zip'],
    ['macOS', faApple, 'Apple silicon · tar.gz', 'macos-arm64.tar.gz'],
    ['Linux', faLinux, 'x64 · Ubuntu 24.04 · tar.gz', 'linux-x64.tar.gz'],
  ]
  function row(icon, system, details, choices) {
    const links = choices.map(([text, asset], i) =>
      `<a class="button${i ? ' secondary' : ''}" href="${files}/birlinn-${asset}" aria-label="${text} for ${system}">${icons.download}${text}</a>`
    ).join('')
    return `<div class="download-row">${brand(icon)}<div><strong>${system}</strong><p>${details}</p></div>
      <div class="packages">${links}</div></div>`
  }
  return `<main class="wrap downloads" id="content">
    <div class="eyebrow">${brand(faRust)} ${tag} alpha · MIT</div>
    <h1>Downloads</h1>
    <p>Open <a href="/docs/lab/">Birlinn Lab</a> to try the framework without a development environment.
    Use the <a href="/docs/cli/">CLI</a> with Rust to build your own desktop app.</p>
    <div class="packages-list">
      ${desktop.map(([name, icon, detail, file]) => row(icon, name, detail, [['Lab', 'lab-' + file], ['CLI', 'cli-' + file]])).join('')}
      ${row(faAndroid, 'Android', 'ARM64 · API 32+ · APK', [['Lab', 'lab-android-arm64.apk'], ['Lab + probes', 'lab-android-arm64-probes.apk']])}
    </div>
    <div class="release-links">
      <a href="${repo}/releases/tag/${tag}">Release notes</a>
      <a href="${files}/SHA256SUMS">SHA-256 checksums</a>
      <a href="${repo}/tree/${tag}">Source code</a>
    </div>
    <article>
      <h2>Before installing</h2>
      <p>Extract the desktop archive first. Windows builds are unsigned. The Mac app is ad hoc signed and has no Apple notarization. Your system may block the app.</p>
      <p>The standard Android app requests no permissions. <strong>Lab + probes</strong> adds camera preview and approximate location tests. Each asks for permission when you start it. The two APKs share an app ID and use a temporary signing key. A new alpha may require uninstalling the old one, which removes the saved note.</p>
      <p>On iOS, use the <a href="/docs/lab/#apple-targets">Xcode instructions</a>. In the browser, <a href="/examples/">try Signal</a>.</p>
      <h2>Use the library</h2>
      <p>For an existing Rust project, add this line under <code>[dependencies]</code> in <code>Cargo.toml</code>.</p>
      ${snippet(`birlinn = { git = "${repo}", tag = "${tag}" }`, 'toml')}
      <p>Starting from scratch? <a href="/docs/">Build your first app</a> or <a href="/first-birlinn.zip">download the starter ZIP</a>.</p>
    </article>
  </main>`
}
export function examples() {
  return `<main id="content" class="wrap example">
 <section><div class="eyebrow">Interactive example</div><h1>Signal</h1>
 <p>One Rust app, two sets of controls. Edit the station name in Rune, then change the waveform speed with a native HTML form.</p>
 <p>Pause the signal in either place. Both controls read the same Rust state.</p>
 <a class="button secondary" href="${repo}/blob/main/rune/examples/browser.rs">${icons.git}View Rust source</a>
 <p class="hint">Also try <a href="/docs/lab/">Birlinn Lab</a> for desktop and Android, or <a href="/docs/">build your first app</a>.</p></section>
 <div class="signal"><div><canvas id="signal" tabindex="0" aria-label="Rune station and waveform controls"></canvas></div>
 <div class="switches"><div>HTML control · <output id="status" aria-live="polite">Loading…</output></div><button class="button" id="control" disabled>Pause</button></div>
 <form id="speed"><label for="rate">Speed</label><input id="rate" name="rate" type="number" value="1" min="1" max="5" required aria-describedby="limits"><span id="limits">1–5×</span><button class="button" id="apply" type="submit" disabled>Apply</button></form>
 <noscript>Enable JavaScript to run WebAssembly.</noscript></div>
 </main>`
}
