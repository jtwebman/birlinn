import { reference } from './src/reference.mjs'
import { build } from 'esbuild'
import { zipSync } from 'fflate'
import { marked } from 'marked'
import { gfmHeadingId, getHeadingList } from 'marked-gfm-heading-id'
import hljs from 'highlight.js/lib/core'
import rust from 'highlight.js/lib/languages/rust'
import bash from 'highlight.js/lib/languages/bash'
import json from 'highlight.js/lib/languages/json'
import {
  readFileSync,
  writeFileSync,
  copyFileSync,
  cpSync,
  mkdirSync,
  statSync,
  existsSync,
  realpathSync,
  rmSync,
} from 'node:fs'
import { execFileSync } from 'node:child_process'
import { dirname, relative, resolve } from 'node:path'
import { layout, home, examples, downloads, docs, repo, escape, icons } from './src/pages.mjs'

const read = (file) => readFileSync(file, 'utf8')
function save(file, data) {
  const path = 'dist/' + file
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, data)
}

// Serve the exact Rust example built by the Rune workspace. No server code or API keys.
const signal = '../rune/target/site'
if (!process.argv.includes('--reuse-signal')) {
  execFileSync(
    process.env.PYTHON || (process.platform === 'win32' ? 'python' : 'python3'),
    ['../rune/web/build.py'],
    { stdio: 'inherit' },
  )
}
// rustdoc and wasm-bindgen emit content-addressed files. Rebuild only the site's
// generated output so obsolete indexes cannot accumulate across deployments.
const output = resolve(import.meta.dirname, 'dist')
if (resolve('dist') !== output || (existsSync(output) && realpathSync(output) !== output)) {
  throw new Error('Expected a local site/dist build directory')
}
rmSync(output, { recursive: true, force: true })
for (const name of [
  'browser.js',
  'browser_bg.wasm',
  'snippets',
  'Rune-LICENSE.txt',
  'Birlinn-LICENSE.txt',
  'Inter-Medium.ttf',
  'Inter-Regular.ttf',
  'Inter-SemiBold.ttf',
  'Inter-LICENSE.txt',
  'IBMPlexMono-LICENSE.txt',
]) {
  cpSync(signal + '/' + name, 'dist/signal/' + name, { recursive: true })
}
cpSync('public', 'dist', { recursive: true })
save(
  'assets/birlinn.svg',
  read('../assets/birlinn.svg').replace(/@media \(prefers-color-scheme:[\s\S]+?\n    }/, ''),
)
copyFileSync('../assets/birlinn.png', 'dist/assets/birlinn.png')
for (const [folder, file, name] of [
  ['@fontsource-variable/inter', 'inter-latin-wght-normal', 'inter'],
  ['@fontsource-variable/fraunces', 'fraunces-latin-standard-italic', 'fraunces'],
  ['@fontsource/ibm-plex-mono', 'ibm-plex-mono-latin-400-normal', 'mono'],
]) {
  const dir = 'node_modules/' + folder
  copyFileSync(dir + '/files/' + file + '.woff2', 'dist/assets/' + name + '.woff2')
  save('licenses/' + name + '.txt', read(dir + '/LICENSE'))
}
save('licenses/icons.txt', read('node_modules/@fortawesome/free-brands-svg-icons/LICENSE.txt'))
save('licenses/three.txt', read('node_modules/three/LICENSE'))
save('licenses/birlinn.txt', read('../LICENSE'))
const starter = {}
for (const name of ['Cargo.toml', 'Cargo.lock', 'README.md', 'src/main.rs', '.gitignore', 'LICENSE']) {
  starter['first-birlinn/' + name] = new Uint8Array(
    readFileSync(name === 'LICENSE' ? '../LICENSE' : 'starter/' + name),
  )
}
save('first-birlinn.zip', zipSync(starter))
await build({
  entryPoints: ['src/main.js', 'src/scene.js', 'src/style.css'],
  outdir: 'dist/assets',
  format: 'esm',
  minify: true,
  legalComments: 'eof',
  bundle: true,
  external: ['/assets/*', '/coast.svg', '/galley.webp', '/signal/*'],
})

hljs.registerLanguage('rust', rust)
hljs.registerLanguage('sh', bash)
hljs.registerLanguage('json', json)
function snippet(code, lang = 'rust') {
  const body = hljs.getLanguage(lang) ? hljs.highlight(code, { language: lang }).value : escape(code)
  return `<div class="sample"><div class="file"><span>${escape(lang === 'sh' ? 'Terminal' : lang === 'rust' ? 'Rust' : lang || 'Text')}</span>
    <button type="button" data-copy>${icons.copy}<span>Copy</span></button></div><pre tabindex="0"><code>${body}</code></pre></div>`
}
marked.use(gfmHeadingId(), { renderer: { code: ({ text, lang }) => snippet(text, lang) } })
const routes = new Map()
const search = []
reference(search)
function page(path, title, desc, body) {
  const html = layout(path, title, desc, body)
  routes.set(path, html)
  save(path === '404' ? '404.html' : path.slice(1) + 'index.html', html)
}
page(
  '/',
  'Birlinn · One codebase. Every shore.',
  'Build a cross-platform Rust app with Rune UI or use the standalone Birlinn core behind your own interface. Explore the v0.1 alpha.',
  home(snippet),
)
page(
  '/examples/',
  'Signal · Live example',
  'Try the same Rust state from a Rune canvas and a native HTML form.',
  examples(),
)
search.push({
  title: 'Signal',
  topic: 'Interactive WebAssembly demo',
  url: '/examples/',
  body: 'Rust HTML web forms shared state Rune WebGL browser',
})
const releaseTag = 'v0.1.0'
page(
  '/downloads/',
  'Downloads · Birlinn',
  'Download Birlinn Lab, the desktop CLI, and the Rust library for the ' + releaseTag + ' alpha.',
  downloads(releaseTag, snippet),
)
search.push({
  title: 'Downloads',
  topic: 'Lab, CLI and library',
  url: '/downloads/',
  body: 'Download install alpha release Windows macOS Linux Android APK CLI Rust library checksums',
})
const nav = docs.map(([slug, title]) => ({ title, path: slug ? '/docs/' + slug + '/' : '/docs/' }))
const relmap = {
  cli: '/docs/cli/',
  'cli/README.md': '/docs/cli/',
  native: '/docs/native/',
  'native/README.md': '/docs/native/',
  'docs/plugins.md': '/docs/plugins/',
  'docs/ui.md': '/docs/ui/',
  'docs/rendering.md': '/docs/rendering/',
  lab: '/docs/lab/',
  'lab/README.md': '/docs/lab/',
  'lab/benchmarks.md': '/docs/benchmarks/',
  'benchmarks/README.md': '/docs/comparison/',
  'rune/README.md': '/docs/rune/',
  rune: '/docs/rune/',
  'plan.md': '/roadmap/',
}
function links(markdown, source) {
  return markdown.replace(/\]\(([^\s)]+)\)/g, (all, target) => {
    if (/^([a-z]+:|\/|#)/.test(target)) return all
    const [file, hash] = target.split('#')
    const resolved = resolve(dirname(source), file)
    const local = relative('..', resolved).replaceAll('\\', '/')
    const link =
      relmap[local] || repo + '/' + (statSync(resolved).isDirectory() ? 'tree' : 'blob') + '/main/' + local
    return '](' + link + (hash ? '#' + hash : '') + ')'
  })
}
function guide(file, path, title, index = -1) {
  const md = links(read(file), file)
  const article = marked
    .parse(md)
    .replaceAll('<table>', '<div class="tabwrap" tabindex="0"><table>')
    .replaceAll('</table>', '</table></div>')
  const headings = getHeadingList().filter((h) => h.level === 2)
  for (const [i, section] of md.split(/^## /m).entries()) {
    const head = headings[i - 1]
    search.push({
      title,
      topic: head?.raw || 'Overview',
      url: path + (head ? '#' + head.id : ''),
      body: section
        .replace(/\]\([^)]+\)/g, ']')
        .replace(/\s+/g, ' ')
        .slice(0, 1800),
    })
  }
  const previous = nav[index - 1],
    next = index >= 0 ? nav[index + 1] : null
  const list = nav
    .map(
      (item) => `<a href="${item.path}" ${item.path === path ? 'aria-current="page"' : ''}>${item.title}</a>`,
    )
    .join('')
  const apiLink = '<a href="/api/birlinn/">API reference</a>'
  const toc = headings.map((h) => `<a href="#${h.id}">${h.text}</a>`).join('')
  const side =
    index >= 0
      ? `<nav class="guides" aria-label="Documentation"><strong>Documentation</strong>${list}${apiLink}</nav>
    <details class="picker"><summary>Documentation menu</summary>${list}${apiLink}</details>`
      : ''
  const footer =
    previous || next
      ? `<nav class="paging" aria-label="Guide pages">${previous ? `<a href="${previous.path}"><small>Previous</small>${previous.title}</a>` : ''}
      ${next ? `<a class="next" href="${next.path}"><small>Next</small>${next.title}</a>` : ''}</nav>`
      : ''
  const body = `<main id="content" class="wrap guide ${index < 0 ? 'solo' : ''}">${side}
    <article>${article}${footer}</article>
    <nav class="contents" aria-label="On this page">${toc ? '<strong>On this page</strong>' + toc : ''}
      <a class="source" href="${repo}/blob/main/${relative('..', file).replaceAll('\\', '/')}">${icons.git}View source</a></nav></main>`
  page(
    path,
    title + ' · Birlinn',
    md
      .split('\n\n')
      .slice(1)
      .find((p) => p.length > 32)
      ?.replace(/[\[\]*#]/g, '')
      .slice(0, 155) || title,
    body,
  )
}
docs.forEach(([, title, file], i) => guide(file, nav[i].path, title, i))
for (const [id, title, file] of [
  ['roadmap', 'Roadmap', '../plan.md'],
  ['privacy', 'Privacy policy', 'content/privacy.md'],
  ['terms', 'Terms of service', 'content/terms.md'],
  ['credits', 'Credits and licenses', 'content/credits.md'],
])
  guide(file, '/' + id + '/', title)
// Block analytics injection on HTML responses. Leave binary assets eligible for compression.
const pages = [...routes.keys(), '/api/birlinn/*', '/api/src/*', '/api/help', '/api/settings', '/404']
save(
  '_headers',
  read('public/_headers') +
    pages
      .map((path) => path + '\n  Cache-Control: public, no-transform, max-age=0, must-revalidate\n')
      .join(''),
)
save('search.json', JSON.stringify(search))
save(
  'sitemap.xml',
  '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
    [...routes.keys()].map((path) => '<url><loc>https://birlinn.dev' + path + '</loc></url>').join('\n') +
    '\n</urlset>',
)
save('robots.txt', 'User-agent: *\nAllow: /\nSitemap: https://birlinn.dev/sitemap.xml\n')
page(
  '404',
  'Page not found',
  'This page could not be found.',
  `<main class="wrap missing" id="content"><h1>Page not found</h1><p>Check the URL or search the docs for a topic.</p><a class="button" href="/docs/">Open the docs</a></main>`,
)
for (const [url, html] of routes) {
  for (const [, href] of html.matchAll(/(?:href|src)="([#/][^"]*)"/g)) {
    const [p, fragment] = href.split('#')
    const target = p || url
    if (!routes.has(target) && !existsSync('dist' + target)) throw Error(url + ' links to missing ' + href)
    if (fragment && !routes.get(target)?.includes('id="' + fragment + '"'))
      throw Error('Missing anchor ' + href + ' from ' + url)
  }
}
console.log('Built and checked ' + routes.size + ' pages in site/dist')
