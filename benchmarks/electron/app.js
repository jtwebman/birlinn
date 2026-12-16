const titles = ['Salt and Stars', 'The Long Crossing', 'A Quiet Island', 'Paper Moons',
  'North of June', 'The Last Orchard', 'Wild Harbour', 'Blue Hour']
const authors = ['Ada Reed', 'Evan Grey', 'Lina Park', 'James Bell',
  'Mina Hart', 'Owen Lee', 'Ria Moss', 'Leo Wells']
const colors = ['#1B645B', '#934839', '#344B79', '#6E426D']
const books = Array.from({length: 10000}, (_, id) => ({
  id, title: titles[id % 8], author: authors[id % 8], read: id % 4 === 0,
}))
const main = document.querySelector('main')
const rows = document.querySelector('#rows')
const input = document.querySelector('input')
const filters = document.querySelectorAll('nav button')
let visible = books, filter = 0, finished = 2500
const mounted = new Map()

function paint() {
  const first = Math.max(0, Math.floor(main.scrollTop / 80) - 2)
  const end = Math.min(visible.length, Math.ceil((main.scrollTop + main.clientHeight) / 80) + 2)
  for (const [i, row] of mounted) {
    if (i < first || i >= end) { row.remove(); mounted.delete(i) }
  }
  for (let i = first; i < end; i++) {
    if (mounted.has(i)) continue
    const book = visible[i]
    const row = document.createElement('article')
    row.style.top = i * 80 + 'px'
    const btn = document.createElement('button')
    btn.setAttribute('aria-pressed', book.read)
    const cover = document.createElement('b')
    cover.style.background = colors[book.id % 4]
    cover.textContent = book.id + 1
    const name = document.createElement('span')
    const title = document.createElement('strong')
    title.textContent = book.title
    name.append(title, book.author)
    btn.append(cover, name, book.read ? 'Read' : 'To read')
    btn.onclick = () => {
      book.read = !book.read
      finished += book.read ? 1 : -1
      update(false)
      mounted.get(Math.min(i, visible.length - 1))?.firstChild.focus({ preventScroll: true })
    }
    row.append(btn)
    rows.insertBefore(row, mounted.get(i + 1) || null)
    mounted.set(i, row)
  }
}

function update(reset = true) {
  const q = input.value.trim().toLowerCase()
  visible = !filter && !q ? books : books.filter(b => (!filter || b.read === (filter === 2)) &&
    (!q || b.title.toLowerCase().includes(q) || b.author.toLowerCase().includes(q)))
  if (reset) main.scrollTop = 0
  document.querySelector('output').textContent = finished + ' read'
  filters.forEach((button, i) => button.setAttribute('aria-pressed', i === filter))
  mounted.clear()
  rows.textContent = visible.length ? '' : 'No matching books'
  rows.style.height = visible.length * 80 + 'px'
  paint()
}
filters.forEach((btn, i) => { btn.onclick = () => { filter = i; update() } })
input.addEventListener('input', () => update())
main.addEventListener('scroll', paint)
new ResizeObserver(paint).observe(main)
update()
