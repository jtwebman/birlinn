const $ = (s) => document.querySelector(s)
const all = (s) => [...document.querySelectorAll(s)]
const nav = $('#nav')
const menu = $('#menu')
function openMenu(value) {
  menu.setAttribute('aria-expanded', String(value))
  nav.classList.toggle('open', value)
}
menu.onclick = () => openMenu(!nav.classList.contains('open'))
document.addEventListener('click', (e) => {
  if (!menu.contains(e.target)) openMenu(false)
})
const dialog = $('#finder')
const input = $('#query')
const matches = $('#matches')
let docs
function render() {
  const words = input.value.toLowerCase().split(/\s+/).filter(Boolean)
  const hits = docs
    .map((item) => {
      const parts = [item.title, item.topic, item.body].map((s) => s.toLowerCase())
      const weight = words.map((word) =>
        parts[0].includes(word) ? 8 : parts[1].includes(word) ? 5 : parts[2].includes(word) ? 1 : 0,
      )
      return { item, score: weight.includes(0) ? 0 : weight.reduce((sum, n) => sum + n, 1) }
    })
    .filter(({ score, item }) => score && (words.length || !item.url.includes('#')))
    .sort((a, b) => b.score - a.score)
    .slice(0, 9)
  matches.replaceChildren()
  if (!hits.length) matches.textContent = 'No results. Try “grid”, “camera” or “storage”.'
  for (const { item } of hits) {
    const link = document.createElement('a')
    const detail = document.createElement('span')
    link.href = item.url
    link.textContent = item.title
    detail.textContent = item.topic
    link.append(detail)
    link.onclick = () => dialog.close()
    matches.append(link)
  }
}
async function search() {
  if (dialog.open) return
  input.value = ''
  dialog.showModal()
  input.focus()
  if (!docs) {
    matches.textContent = 'Loading guides…'
    try {
      docs = await (await fetch('/search.json')).json()
    } catch {
      matches.textContent = 'Search unavailable. Use the documentation menu.'
      return
    }
  }
  render()
}
$('.search').onclick = search
dialog.querySelector('button').onclick = () => dialog.close()
dialog.onclick = (e) => {
  if (e.target === dialog) dialog.close()
}
input.oninput = () => docs && render()
dialog.onkeydown = (e) => {
  const list = [input, ...matches.querySelectorAll('a')]
  if (e.key === 'Enter' && e.target === input) {
    e.preventDefault()
    list[1]?.click()
  }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    list[(list.indexOf(e.target) + (e.key === 'ArrowUp' ? -1 : 1) + list.length) % list.length].focus()
  }
}
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') openMenu(false)
  if (
    e.key === '/' &&
    !e.metaKey &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.target.closest('input,textarea,canvas,[contenteditable]')
  ) {
    e.preventDefault()
    search()
  }
})
for (const b of all('[data-copy]')) {
  b.onclick = async () => {
    const pre = b.closest('.sample').querySelector('pre')
    const label = b.querySelector('span')
    try {
      await navigator.clipboard.writeText(pre.textContent)
      label.textContent = 'Copied'
    } catch {
      window.getSelection().selectAllChildren(pre)
      label.textContent = 'Selected'
    }
    setTimeout(() => (label.textContent = 'Copy'), 1700)
  }
}
for (const b of all('[data-example]')) {
  b.onclick = () => {
    for (const tab of all('[data-example]')) tab.setAttribute('aria-pressed', String(tab === b))
    for (const panel of all('[data-about],[data-code]')) {
      panel.hidden = (panel.dataset.about ?? panel.dataset.code) !== b.dataset.example
    }
  }
}
if ($('#sea')) {
  const play = async () => {
    try {
      const { launch } = await import('/assets/scene.js')
      launch($('#sea'), $('#motion'))
    } catch {
      // The poster is already in place for browsers with no suitable GPU.
      $('#motion').hidden = true
    }
  }
  const motion = $('#motion')
  if (matchMedia('(prefers-reduced-motion: reduce)').matches || navigator.connection?.saveData) {
    motion.classList.add('stopped')
    motion.setAttribute('aria-label', 'Play animation')
    motion.hidden = false
    motion.onclick = async () => {
      await play()
      if (!motion.hidden && motion.classList.contains('stopped')) motion.click()
    }
  } else play()
}
if ($('#signal')) {
  try {
    const { default: start } = await import('/signal/browser.js')
    await start()
  } catch (e) {
    $('#status').textContent = 'Signal is unavailable. Try reloading or opening the source.'
    console.error(e)
  }
}
