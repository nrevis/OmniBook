'use strict'
const icons = {
  book: 'M12 6Q8 3 2 4v15q6-1 10 2 4-3 10-2V4Q16 3 12 6v15',
  rail: 'M3 4h18v16H3Zm6 0v16',
  down: 'm6 9 6 6 6-6',
  order: 'M3 5h11M3 11h7M3 17h4M17 5v14l-4-4m4 4 4-4',
  cards: 'M3 3h6v7H3Zm0 11h6v7H3Zm10-9h8m-8 4h5m-5 7h8m-8 4h5',
  rows: 'M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11',
  notes: 'M4 3h16v13l-6 5H4zm10 18v-6h6M8 7h8m-8 4h5',
  magnify: 'M15 15l6 6M10 18a8 8 0 1 1 0-16 8 8 0 1 1 0 16M6 10h8m-4-4v8',
  refresh: 'M20 5v5h-5M4 19v-5h5m11-4a8 8 0 0 0-15-2m-1 6a8 8 0 0 0 15 2',
  help: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M9 9a3 3 0 1 1 5 2l-2 2v1m0 3v.2',
  palette: 'M12 3a9 9 0 1 0 0 18c5 0 0-5 4-5h2c6 0 4-13-6-13M7 12v.3m3-5v.3m5 .4v.3m2 3v.3',
  box: 'M4 20V4m5 0v16m4-16v16m3-15 5 14',
  plus: 'M12 4v16M4 12h16',
  search: 'M15 15l6 6M10 18a8 8 0 1 1 0-16 8 8 0 1 1 0 16',
  menu: 'M5 5h14M5 12h14M5 19h14',
  next: 'm9 5 7 7-7 7',
  back: 'm15 5-7 7 7 7',
  grid: 'M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z',
  filter: 'M3 7h3m5 0h10M3 17h10m5 0h3M6 4h5v6H6ZM13 14h5v6h-5Z',
  recent: 'M12 6v6l4 2M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0',
  folder: 'M2 19V5a1 1 0 0 1 1-1h6l3 3h9a1 1 0 0 1 1 1v11H2Z',
  people: 'M3 20c0-7 12-7 12 0M9 12a4 4 0 1 1 0-8 4 4 0 1 1 0 8m7-7q6 3 0 7m1 3q5 1 4 5',
  badge: 'M5 3h14v18l-7-5-7 5Z',
  play: 'M7 4v16l12-8Z',
  sun: 'M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0',
  layers: 'M2 8l10-5 10 5-10 5ZM2 12l10 5 10-5M2 16l10 5 10-5',
  pin: 'M3 3h9l9 9-9 9-9-9ZM8 7v1',
}
const el = (q) => document.querySelector(q)
const icon = (k) =>
  k
    ? `<svg viewBox="0 0 24 24" fill="${k === 'play' ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icons[k]}"/></svg>`
    : ''

const button = (a, t, k = '', cls = '', label = '') =>
  `<button data-a="${a}" class="${cls}" ${label ? `aria-label="${label}" title="${label}"` : ''}>${icon(k)}${t}</button>`
const tabs = (action, labels, sel) =>
  labels.map((t, i) => button(`${action}:${i}`, t, '', i === sel ? 'on' : '')).join('')
Object.assign(icons, {
  tempo: 'M4 17a9 9 0 1 1 16 0M12 14l5-6M6 11l1 1m5-6v1m-2 8a2 2 0 1 1 4 0 2 2 0 1 1-4 0',
  phones: 'M3 16v-4a9 9 0 0 1 18 0v4M3 13h4v7H5a2 2 0 0 1-2-2ZM21 13h-4v7h2a2 2 0 0 0 2-2Z',
  full: 'M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6',
  pause: 'M8 5v14m8-14v14',
})

const root = el('#app'),
  modal = el('dialog')
const esc = (s) =>
  String(s ?? '').replace(
    /[<>&"']/g,
    (x) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;', "'": '&#39;' })[x],
  )
const post = (action, params = {}) => window.ipc.postMessage(JSON.stringify({ ...params, action }))
let seq = 0,
  waiting = new Map(),
  messageTimer
const call = (action, args = {}) =>
  new Promise((resolve, reject) => {
    const id = ++seq
    waiting.set(id, { resolve, reject })
    post(action, { ...args, seq: id })
  })
function notice(text, timeout = 4300) {
  clearTimeout(messageTimer)
  el('#notice').textContent = text || ''
  if (timeout) messageTimer = setTimeout(() => notice('', 0), timeout)
}
function report(e) {
  notice(e.message || String(e))
}
window.receive = (packet) => {
  if (packet.progress) return showProgress(packet.progress)
  if (!packet.seq) {
    hideProgress()
    if (packet.error) return notice(packet.error)
    return accept(packet.data).catch(report)
  }
  const task = waiting.get(packet.seq)
  if (!task) return
  waiting.delete(packet.seq)
  if (packet.error) task.reject(new Error(packet.error))
  else task.resolve(packet.cancel ? null : packet.data)
}
let books = [],
  folders = [],
  group = 0,
  fmt = 0,
  query = '',
  chosen = 0,
  author = '',
  directoryHistory = [],
  mode = 'library'
let doc = null,
  book = null,
  at = 0,
  end = 0,
  clock = 0,
  wordTimer = 0,
  saver = 0,
  slim = false,
  historyPages = [],
  scroll = 0
// Color roles follow Flux Reader: canvas, surface, foreground, accent.
// Experimental frames remain independent from the selected palette.
const palettes = [
  ['Классика', 'f8f8fc ffffff 232338 59449f', '11121d 1b1d2c efeafa c2a8ff'],
  ['Стандарт', 'f8f9fc ffffff 1a1c20 465d95', '111318 17191f e9eaf0 b9c6ff'],
  ['Бумага', 'f8f5ee fffcf5 24221f 40558a', '191714 211e1a ede4d5 d3b683'],
  ['Сепия', 'f1e4ca f8ecd5 342a20 76583b', '211a14 2a2119 f0dfc4 d2a86b'],
  ['Nord', 'eceff4 e5e9f0 2e3440 416681', '2e3440 3b4252 eceff4 88c0d0'],
  ['Dracula', 'f8f8f2 ffffff 282a36 6d47a8', '191a21 282a36 f8f8f2 bd93f9'],
  ['Solarized', 'fdf6e3 eee8d5 455c63 166194', '002b36 073642 eee8d5 63b7f2'],
  ['Catppuccin', 'eff1f5 e6e9ef 4c4f69 7331bf', '11111b 181825 cdd6f4 cba6f7'],
  ['Gruvbox', 'fbf1c7 f2e5bc 3c3836 825108', '1d2021 282828 ebdbb2 fabd2f'],
  ['Rosé Pine', 'faf4ed fffaf3 464261 6f528e', '232136 2a273f e0def4 c4a7e7'],
  ['CMX Purple', 'faf7ff ffffff 2b2434 7049a7', '111019 191724 e0def4 c4a7e7'],
  ['Моно', 'ffffff fafafa 000000 000000', '000000 0b0b0b ffffff ffffff'],
  ['Мягкий моно', 'f4f4f4 fafafa 1e1e1e 111111', '111111 181818 e8e8e8 f4f4f4'],
  ['OLED', null, '000000 0a0a0d f1f1f4 b9c6ff'],
  ['Wasteland', null, '071107 0d190d d3edae ffb229'],
  ['Cyberpunk', null, '070a19 10172b e1f7ff 37e7ff'],
]
const systemTheme = matchMedia('(prefers-color-scheme: dark)')
const mac = /Mac/.test(navigator.platform)
const storage = {
  skin: 0,
  appearance: 0,
  fx: false,
  layout: 0,
  rail: true,
  spread: false,
  sort: 0,
  zoom: 21,
  wpm: 280,
  custom: ['#f5f2ea', '#fffdf8', '#29261f', '#715634'],
}
try {
  const saved = JSON.parse(localStorage.getItem('omni-book-ui') || '{}')
  if (saved.layout == null && saved.list) saved.layout = 1
  if (saved.appearance == null && saved.dim != null) saved.appearance = saved.dim ? 2 : 1
  for (const [field, max] of Object.entries({
    skin: 2,
    layout: 2,
    sort: 3,
    appearance: 2,
    palette: palettes.length,
  })) {
    if (Number.isInteger(saved[field]) && saved[field] >= 0 && saved[field] <= max)
      storage[field] = saved[field]
  }
  for (const field of ['fx', 'rail', 'spread']) {
    if (typeof saved[field] === 'boolean') storage[field] = saved[field]
  }
  if (Number.isInteger(saved.zoom) && saved.zoom >= 14 && saved.zoom <= 48) storage.zoom = saved.zoom
  if (Number.isInteger(saved.wpm) && saved.wpm >= 60 && saved.wpm <= 1200) storage.wpm = saved.wpm
  if (
    Array.isArray(saved.custom) &&
    saved.custom.length === 4 &&
    saved.custom.every((c) => /^#[0-9a-f]{6}$/i.test(c))
  )
    storage.custom = saved.custom
} catch {}
const pref = storage
if (!Number.isInteger(pref.palette)) pref.palette = [0, 14, 15][pref.skin] ?? 0
const last = () => books.reduce((best, b) => (b.last > (best?.last || 0) && b.pct < 100 ? b : best), null)
const dark = () => (pref.appearance === 0 ? systemTheme.matches : pref.appearance === 2)
function colors(n) {
  const p = palettes[n]
  if (!p) return pref.custom
  return p[dark() || !p[1] ? 2 : 1].split(' ').map((value) => '#' + value)
}
function luminance(color) {
  const rgb = color
    .slice(1)
    .match(/../g)
    .map((c) => {
      const v = parseInt(c, 16) / 255
      return v < 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
    })
  return rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722
}
function contrast(a, b) {
  const x = luminance(a),
    y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}
function theme() {
  const main = el('main')
  const [paper, panel, text, ink] = colors(pref.palette)
  main.className = [['', 'w', 'c'][pref.skin], pref.skin && pref.fx ? 'fx' : '', slim ? 'slim' : ''].join(' ')
  main.style.colorScheme = luminance(paper) < 0.3 ? 'dark' : 'light'
  for (const [k, v] of Object.entries({ paper, panel, text, ink })) main.style.setProperty('--' + k, v)
  try {
    localStorage.setItem('omni-book-ui', JSON.stringify(pref))
  } catch {}
}
systemTheme.addEventListener('change', theme)
function preferences() {
  const custom = pref.palette === palettes.length
  const picker = [...palettes.map((p) => p[0]), 'Своя']
    .map((name, i) => {
      const [bg, , fg, accent] = colors(i)
      return button(
        'palette:' + i,
        `<span class="swatch" style="background:${bg};color:${fg};border-bottom-color:${accent}">Aa</span>${name}`,
        '',
        i === pref.palette ? 'on' : '',
      )
    })
    .join('')
  dialog(
    'Оформление',
    '<h3>Стиль интерфейса</h3><div class="row tabs">' +
      tabs('skin', names, pref.skin) +
      '</div>' +
      (pref.skin ? button('fx', 'Эффект экрана · ' + (pref.fx ? 'вкл' : 'выкл'), 'layers', 'outline') : '') +
      '<h3>Палитра</h3><div class="row tabs">' +
      tabs('appearance', ['Системная', 'Светлая', 'Тёмная'], pref.appearance) +
      '</div>' +
      '<div class="palettes">' +
      picker +
      '</div>' +
      (custom
        ? '<form id="paint">' +
          ['Фон', 'Панели', 'Текст', 'Акцент']
            .map((n, i) => `<label>${n}<input type="color" value="${pref.custom[i]}"></label>`)
            .join('') +
          '</form><div id="contrast" role="status"></div>' +
          button('applyColors', 'Применить цвета', '', 'outline')
        : palettes[pref.palette][1]
          ? ''
          : '<p>Эта палитра всегда тёмная.</p>'),
  )
}
function setColors() {
  const values = Array.from(modal.querySelectorAll('input[type=color]'), (node) => node.value)
  if (values.slice(0, 2).some((bg) => values.slice(2).some((fg) => contrast(bg, fg) < 4.5))) {
    el('#contrast').textContent = 'Для читаемости увеличьте контраст текста и акцента с фоном и панелями.'
    return
  }
  pref.custom = values
  theme()
  preferences()
}

function dialog(title, content) {
  stop()
  modal.innerHTML = `<div class="spread"><h2>${esc(title)}</h2>${button('close', '✕', '', '', 'Закрыть')}</div><div class="stack">${content}</div>`
  if (!modal.open) modal.showModal()
  modal.setAttribute('aria-label', title)
}
function cover(b) {
  const color = parseInt(b.id.slice(0, 4), 16) % 360
  return `<span class="cover">${b.cover ? `<img loading="lazy" src="${esc(b.cover)}" alt="">` : `<span class="fallback" style="--h:${color}"><strong>${esc(b.title)}</strong><em>${esc(b.fmt.toUpperCase())}</em></span>`}</span>`
}
const filters = ['Все форматы', 'FB2 и EPUB', 'PDF', 'Текст', 'Комиксы']
const orders = ['Недавние', 'Название', 'Автор', 'Прогресс']
const groups = ['Все книги', 'Продолжаю', 'Закладки', 'Авторы', 'Коллекции', 'Папки']
const names = ['Обычный', 'Wasteland', 'Cyberpunk']
const collation = new Intl.Collator('ru', { numeric: true, sensitivity: 'base' })
const norm = (s) => s.toLocaleLowerCase().replaceAll('ё', 'е')
const searchable = new WeakMap()
let directory = '',
  entries = [],
  more = null,
  rendered = 0
function visible() {
  const q = norm(query).trim().split(/\s+/)
  const compare = [
    (a, b) => b.last - a.last,
    (a, b) => collation.compare(a.title, b.title),
    (a, b) => collation.compare(a.author, b.author),
    (a, b) => b.pct - a.pct,
  ][pref.sort]
  return books
    .filter((b) => {
      if (group === 1 && (!b.last || b.pct >= 100)) return false
      if (group === 2 && !b.marks) return false
      if (group === 3 && b.author !== author) return false
      if (group === 4 && !b.folders.includes(author)) return false
      if (
        fmt &&
        ![[], ['fb2', 'epub'], ['pdf'], ['txt', 'md', 'markdown'], ['cbz', 'cbr']][fmt].includes(b.fmt)
      )
        return false
      if (!q[0]) return true
      if (!searchable.has(b))
        searchable.set(
          b,
          norm([b.title, b.author, b.series, b.fmt, b.directory, ...b.groups, ...b.folders].join(' ')),
        )
      return q.every((word) => searchable.get(b).includes(word))
    })
    .sort(compare)
}
function facets(type) {
  return [...new Set(books.flatMap((b) => (type === 3 ? [b.author] : b.folders)).filter(Boolean))].sort(
    collation.compare,
  )
}
const cleanPath = (p) => (p || '').replaceAll('\\', '/').replace(/\/$/, '') || '/'
const basename = (path) => path.split('/').pop() || path
const plural = new Intl.PluralRules('ru')
const bookCount = (n) => n + ' ' + ({ one: 'книга', few: 'книги', many: 'книг' }[plural.select(n)] || 'книг')
const under = (p, dir) => (dir === '/' ? p.startsWith('/') : p.startsWith(dir + '/'))
function browse(all) {
  const directories = new Map(),
    files = []
  const sources = folders.map(cleanPath).sort((a, b) => a.length - b.length)
  for (const b of all) {
    if (!b.directory) {
      if (!directory) files.push(b)
      continue
    }
    const p = cleanPath(b.directory)
    if (p === directory) {
      files.push(b)
      continue
    }
    let dir
    if (!directory) dir = sources.find((f) => p === f || under(p, f)) || p
    else if (under(p, directory)) {
      const prefix = directory === '/' ? '/' : directory + '/'
      dir = prefix + p.slice(prefix.length).split('/')[0]
    } else continue
    directories.set(dir, (directories.get(dir) || 0) + 1)
  }
  return [...directories.entries()]
    .map(([dir, count]) => ({ dir, count, title: basename(dir) }))
    .sort((a, b) => collation.compare(a.title, b.title))
    .concat(files)
}
function sidebar() {
  const counts = [
    books.length,
    books.filter((b) => b.last && b.pct < 100).length,
    books.filter((b) => b.marks).length,
    facets(3).length,
    facets(4).length,
    new Set(books.map((b) => b.directory).filter(Boolean)).size,
  ]
  return (
    groups
      .map((g, i) =>
        button(
          'group:' + i,
          g + '<small>' + counts[i] + '</small>',
          ['box', 'recent', 'badge', 'people', 'layers', 'folder'][i],
          group === i ? 'chosen' : '',
        ),
      )
      .join('') + button('audio', 'Аудиокниги', 'phones')
  )
}
const select = (id, label, options, selected, k) =>
  `<label class="picker">${icon(k)}<select id="${id}" aria-label="${label}" title="${label}">${options.map((t, i) => `<option value="${i}" ${i === selected ? 'selected' : ''}>${t}</option>`).join('')}</select>${icon('down')}</label>`
const narrow = matchMedia('(max-width: 860px)')
function library() {
  mode = 'library'
  slim = false
  theme()
  title('Библиотека')
  const heading = group === 0 ? 'Библиотека' : groups[group]
  const layouts = ['Обложки', 'Карточки', 'Список без обложек']
  root.innerHTML = `<div class="frame ${pref.rail ? '' : 'collapsed'}" id="desk"><aside>
    <nav aria-label="Разделы">${sidebar()}</nav><div class="fill"></div><nav>${button('prefs', 'Оформление', 'palette') + button('help', 'Справка', 'help')}</nav></aside>
    <section><div class="spread top"><div class="row">${button('rail', '', 'rail', '', narrow.matches ? 'Разделы' : pref.rail ? 'Свернуть панель' : 'Показать панель')}<h1>${heading}</h1><small id="count"></small></div>
    <div class="titlebar"><label class="panel search">${icon('search')}<input id="query" type="search" aria-label="Поиск" placeholder="Книга или автор"></label>
    ${button('refresh', '', 'refresh', 'outline', 'Обновить папки · F5') + button('add', 'Добавить', 'plus', 'primary')}</div></div>
    <div class="spread tools"><div class="row">${select('filter', 'Формат', filters, fmt, 'filter') + select('sort', 'Сортировка', orders, pref.sort, 'order')}</div>
    <div class="layouts" role="group" aria-label="Вид библиотеки">${layouts.map((label, i) => button('layout:' + i, '', ['grid', 'cards', 'rows'][i], pref.layout === i ? 'on' : '', label)).join('')}</div></div>
    <div id="books"></div></section></div>`
  el('#query').value = query
  el('#query').oninput = (e) => {
    query = e.target.value
    chosen = 0
    tiles()
  }
  el('#sort').onchange = (e) => {
    pref.sort = Number(e.target.value)
    theme()
    chosen = 0
    tiles()
  }
  el('#filter').onchange = (e) => {
    fmt = Number(e.target.value)
    chosen = 0
    tiles()
  }
  el('[data-a="rail"]').setAttribute('aria-expanded', String(pref.rail && !narrow.matches))
  document
    .querySelectorAll('.layouts button')
    .forEach((item, i) => item.setAttribute('aria-pressed', String(i === pref.layout)))
  tiles()
}
function tile(r, n) {
  const cls = 'tile' + (chosen === n ? ' focus' : '')
  if (r.dir)
    return `<button class="${cls} folder" data-a="dir:${n}" title="${esc(r.dir)}">${icon('folder')}<span class="meta"><b>${esc(r.title)}</b></span><small>${bookCount(r.count)}</small>${icon('next')}</button>`
  return `<button class="${cls}" data-a="open:${r.id}" title="${esc(r.title)}">${pref.layout === 2 ? '' : cover(r)}
    <div class="meta"><b>${r.marks ? '◆ ' : ''}${esc(r.title)}</b><small>${esc(r.author || (pref.layout ? '—' : r.fmt.toUpperCase()))}${pref.layout ? '' : ' · ' + r.pct + '%'}</small></div>
    ${pref.layout ? `<small class="ext">${esc(r.fmt.toUpperCase())}</small>` : ''}
    <span class="track"><i style="width:${r.pct}%"></i></span>${pref.layout ? `<small class="percent">${r.pct}%</small>` : ''}</button>`
}
function showMore(until = rendered + 100) {
  const shelf = el('.shelf')
  if (!shelf || rendered >= entries.length) return
  const stop = Math.min(until, entries.length)
  let html = ''
  for (; rendered < stop; rendered++) html += tile(entries[rendered], rendered)
  shelf.insertAdjacentHTML('beforeend', html)
  more?.disconnect()
  if (rendered < entries.length) {
    more = new IntersectionObserver(
      ([entry], observer) => {
        if (entry.isIntersecting && observer === more) showMore()
      },
      { rootMargin: '600px' },
    )
    more.observe(shelf.lastElementChild)
  }
}
function tiles() {
  more?.disconnect()
  more = null
  const all = visible(),
    b = last()
  entries = group === 5 ? browse(all) : all
  chosen = Math.max(0, Math.min(entries.length - 1, chosen))
  const count = group === 5 ? entries.reduce((sum, e) => sum + (e.count || 1), 0) : all.length
  el('#count').textContent =
    group === 5 ? bookCount(count) : count === books.length ? count : count + ' из ' + books.length
  const resume =
    b && !fmt && !group && !query && pref.layout === 0
      ? `<button class="panel resume" data-a="open:${b.id}">${cover(b)}<div class="fill"><div class="cap">Продолжить</div><h2>${esc(b.title)}</h2><small>${esc(b.author)}</small></div>
 <div class="meter"><div class="spread"><small>${esc(b.fmt.toUpperCase())}</small><b class="stat">${b.pct}%</b></div><div class="track"><i style="width:${b.pct}%"></i></div></div><span class="play">${icon('next')}</span></button>`
      : ''
  let path = ''
  if (group === 5)
    path = `<div class="path row">${directory ? button('up', '', 'back', '', 'На уровень выше') : ''}<span class="truncate" title="${esc(directory)}">${esc(directory || 'По расположению на диске')}</span>${button('sources', 'Источники', 'folder', 'outline')}</div>`
  if (group === 3 || group === 4)
    path = `<div class="path row">${button('group:' + group, '<span class="truncate">' + esc(author) + '</span>', 'down', 'outline')}</div>`
  let body
  if (!books.length)
    body = `<div class="welcome">${icon('book').replace('<svg ', '<svg class="hero" ')}<h2>Откройте первую книгу</h2><p>Перетащите книги сюда или добавьте папку. Файлы останутся на месте.</p>
    <div class="toolbar">${button('books', 'Выбрать книги', 'plus', 'cta') + button('folder', 'Добавить папку', 'folder', 'cta')}</div><small>FB2 · EPUB · PDF · TXT · Markdown · ZIP · CBZ · CBR</small></div>`
  else
    body = entries.length
      ? `<div class="shelf ${pref.layout ? 'list' : ''} ${pref.layout === 2 ? 'plain' : ''}"></div>`
      : `<div class="empty">Ничего не найдено. ${button('clear', 'Все книги', '', 'on')}</div>`
  el('#books').innerHTML = path + resume + body
  rendered = 0
  showMore(Math.max(100, chosen + 50))
}
function selectedBook(rapid = false) {
  const item = entries[chosen]
  if (!item) return
  return dispatch(item.dir ? 'dir:' + chosen : (rapid ? 'rapid:' : 'open:') + item.id)
}
function showProgress({ done = 0, total = 0, stage = 'Добавляю книги' }) {
  const status = el('#progress')
  status.hidden = false
  const meter = el('#progress progress')
  el('#progress span').textContent = stage || 'Добавляю книги'
  if (total > 0) {
    meter.max = total
    meter.value = done
    el('#progress b').textContent = `${Math.floor(Math.min(1, done / total) * 100)}% · ${done} из ${total}`
  } else {
    meter.removeAttribute('value')
    el('#progress b').textContent = done ? String(done) : '…'
  }
}
function hideProgress() {
  el('#progress').hidden = true
}
let windowTitle = ''
function title(text) {
  if (text !== windowTitle) {
    windowTitle = text
    post('title', { title: text })
  }
}

async function accept(data) {
  if (!data) return
  stop()
  audio.pause()
  if (data.tracks) {
    if (data.library) {
      books = data.library.books
      folders = data.library.folders
    }
    loadAudio(data)
  } else {
    books = data.books
    folders = data.folders
    library()
    if (data.auto) await open(data.auto)
    else if (data.notice && query && !visible().length) {
      query = ''
      tiles()
    }
  }
  if (data.notice) notice(data.notice)
}
async function scan(a) {
  if (a === 'refresh' && !folders.length) return act('folder')
  if (a === 'scanAudio' && !sound.folders.length) return act('audioFolder')
  stop()
  audio.pause()
  await saveActive()
  showProgress({ stage: 'Подготовка' })
  try {
    const data = await call(a)
    if (data?.tracks) {
      loadAudio(data)
      notice(data.notice)
    } else if (data) await accept(data)
  } finally {
    hideProgress()
  }
}
function stop() {
  clearTimeout(wordTimer)
  wordTimer = 0
  if (el('#run')) el('#run').innerHTML = icon('play') + 'Читать'
}
async function open(id, speed = false) {
  if (!id) return
  if (mode === 'audio') audio.pause()
  await saveActive()
  stop()
  audio.pause()
  const b = books.find((x) => x.id === id)
  if (!b) throw Error('Обновите библиотеку')
  notice('Открываю книгу…', 0)
  const data = await call('open', { id, spread: pref.spread })
  graphicZoom = 1
  more?.disconnect()
  title(b.title)
  notice('')
  if (mode === 'library') scroll = scrollY
  if (data.warning) notice(data.warning)
  book = b
  doc = data
  at = Math.max(0, Math.min(data.at, (data.body?.length || data.pages) - 1))
  clock = Date.now()
  mode = speed && data.body ? 'speed' : 'reader'
  historyPages = []
  slim = false
  render()
  scrollTo(0, 0)
  await saveBook()
}
async function saveBook(mark = false, note = '') {
  clearTimeout(saver)
  if (!doc || !['reader', 'speed'].includes(mode)) return
  const view = doc,
    b = book
  const seconds = Math.floor((Date.now() - clock) / 1000)
  clock += seconds * 1000
  const reply = await call(mark ? 'mark' : 'position', { id: b.id, at, seconds, note })
  b.pct = reply.pct
  b.last = reply.last
  view.marks = reply.marks
  b.marks = reply.marks.length
}
async function saveActive() {
  if (mode === 'audio') await saveTrack()
  else await saveBook()
}
function delayedSave() {
  clearTimeout(saver)
  saver = setTimeout(() => saveBook().catch(report), 550)
}
function chapter(position = at) {
  let i = 0
  while (i + 1 < doc.chapters.length && doc.chapters[i + 1][1] <= position) i++
  return i
}
const focusButtons = () =>
  button('slim', '', 'layers', 'outline', 'Скрыть панели · H') +
  (mac ? '' : button('full', '', 'full', 'outline', 'Во весь экран · F11'))
const recover = () => '<button id="recover" data-a="slim">Панели · H</button>'
function pct() {
  return Math.round(100 * (doc.body ? at / doc.body.length : (at + 1) / doc.pages))
}
function movePosition(next) {
  const body = doc.body
  at = Math.max(0, Math.min(next, body.length - 1))
  if (at && /[\uDC00-\uDFFF]/.test(body[at])) at--
}
let graphicZoom = 1
function reader() {
  const g = doc.graphic
  const spread = pref.spread && (!g || doc.graphicNext)
  const buttons =
    (g
      ? ''
      : button('chapter', '', 'menu', '', 'Оглавление') +
        button('search', '', 'search', '', 'Поиск в книге') +
        button('speed', 'Скорочтение', 'tempo', '', 'Скорочтение · R')) +
    button('bookmark', '', 'badge', doc.marks.some((m) => m.at === at) ? 'on' : '', 'Закладка · B') +
    button('marks', '', 'notes', '', 'Закладки и заметки') +
    button(
      'spread',
      '',
      'book',
      pref.spread ? 'on' : '',
      (pref.spread ? 'Одна страница' : 'Разворот') + ' · D',
    ) +
    (g
      ? button('font', '', 'magnify', '', 'Масштаб страниц')
      : button('font', 'Aa', '', '', 'Размер шрифта')) +
    button('prefs', '', 'palette', '', 'Оформление') +
    focusButtons()
  const page = (url, n) =>
    g ? `<img class="page" alt="Страница ${n}" src="${esc(url)}">` : '<article></article>'
  const pageNumber = at + 1 + (spread ? '–' + (at + 2) : '') + ' / ' + doc.pages
  root.innerHTML = `<div class="reader"><div class="spread bar"><div class="row">${button('back', '', 'back', '', 'К библиотеке')}<b class="truncate">${esc(book.title)}</b></div><div class="toolbar">${buttons}</div></div>
    <div class="sheet ${g ? 'graphic' : 'text'} ${spread ? 'pair' : ''}"><div class="leaves">${page(g, at + 1)}${spread ? page(doc.graphicNext, at + 2) : ''}</div></div>
    <div class="spread bottom">${button('prev', '', 'back', '', 'Назад')}<small class="truncate">${g ? pageNumber : esc(doc.chapters[chapter()][0])}</small>
    <input id="seek" type="range" min="0" max="${(g ? doc.pages : doc.body.length) - 1}" value="${at}" aria-label="Позиция">
    <b class="stat">${pct()}%</b>${button('next', '', 'next', 'on', 'Вперёд')}</div></div>${recover()}`
  el('[data-a="spread"]').setAttribute('aria-pressed', String(pref.spread))
  el('#seek').onchange = (e) => {
    historyPages = []
    go(+e.target.value).catch(report)
  }
  fit()
  el('.sheet').onclick = (e) => {
    if (!getSelection().isCollapsed || (g && graphicZoom > 1)) return
    const x = (e.clientX - e.currentTarget.getBoundingClientRect().left) / e.currentTarget.clientWidth
    if (x < 0.2) dispatch('prev')
    else if (x > 0.8) dispatch('next')
  }
}

// Preserve the original UTF-16 offsets used by the native UTF-8 conversion.
const joined = /^[,.;:!?…%)\]»”’]/u
const listItem = /^([ \t]*)(?:([-*+•‣▪◦])|(\d{1,6})[.)])[ \t]+(.+)$/u
function typeset(paper, start, stop, chapterIndex) {
  const body = doc.body,
    header = doc.chapters[chapterIndex]
  const heading = header[1] === start ? body.slice(start, Math.min(start + 180, stop)).split('\n', 1)[0] : ''
  const title = heading && heading.replace(/^#+\s*/u, '').trim() === header[0] ? heading : ''
  const fragment = document.createDocumentFragment()
  let list = null
  if (title) {
    const h = document.createElement('h2')
    h.textContent = header[0]
    fragment.append(h)
  }
  const lines = body
    .slice(start + title.length, stop)
    .trimEnd()
    .replace(/^\s*\n/, '')
    .replace(/\n[ \t]*(?=[,.;:!?…%)\]»”’])/gu, '')
    .split(/\r?\n/)
  for (const raw of lines) {
    const line = raw.trimEnd()
    if (!line) continue
    const item = line.match(listItem)
    const text = (item ? item[4] : line).replace(/[ \t\u00a0]+(?=[,.;:!?…%)\]»”’])/gu, '')
    if (item) {
      const kind = item[3] ? 'ol' : 'ul'
      if (!list || list.localName !== kind) {
        list = document.createElement(kind)
        fragment.append(list)
      }
      const li = document.createElement('li')
      li.textContent = text
      if (item[3]) li.value = Number(item[3])
      li.style.marginLeft = Math.min(item[1].length * 0.5, 4) + 'em'
      list.append(li)
    } else {
      list = null
      const p = document.createElement('p')
      p.textContent = text
      fragment.append(p)
    }
  }
  paper.replaceChildren(fragment)
}
function wordStart(body, n, floor) {
  while (n > floor && /\s/u.test(body[n - 1])) n--
  while (n > floor && !/\s/u.test(body[n - 1])) n--
  return n
}
function skipSpace(body, n) {
  while (n < body.length && /\s/u.test(body[n])) n++
  return n
}
function boundary(body, start, fit, limit) {
  if (fit >= limit) return limit
  let next = fit
  if (!/\s/u.test(body[fit]) && !/\s/u.test(body[fit - 1])) next = wordStart(body, fit, start)
  // Glue punctuation and list markers to a neighbouring word, also across hard line breaks.
  if (joined.test(body[skipSpace(body, next)])) next = wordStart(body, next, start)
  const trailing = body.slice(start, next).match(/(?:^|\n)[ \t]*([-*+•‣▪◦]|\d{1,6}[.)])[ \t]*$/u)
  if (trailing) next = start + trailing.index
  if (next > start && body.slice(start, next).trim()) return next
  // A single word can be wider than the whole page.
  if (/[\uDC00-\uDFFF]/.test(body[fit])) fit++
  while (fit < limit && (joined.test(body[fit]) || /\p{Mark}/u.test(body[fit]))) fit++
  return fit
}
// Find the longest span fitting this leaf in either direction. A reverse search
// also works immediately after restoring a saved position or changing text size.
function measure(paper, from, reverse = false) {
  const body = doc.body
  const chapterIndex = chapter(reverse ? Math.max(0, from - 1) : from)
  let limit = reverse
    ? Math.max(0, from - 12000, doc.chapters[chapterIndex][1])
    : Math.min(body.length, from + 12000, doc.chapters[chapterIndex + 1]?.[1] ?? body.length)
  if (!reverse) {
    while (limit < body.length && joined.test(body[limit])) limit++
  }
  let low = 1,
    high = Math.abs(limit - from)
  while (low < high) {
    const length = Math.ceil((low + high) / 2)
    typeset(paper, reverse ? from - length : from, reverse ? from : from + length, chapterIndex)
    if (paper.scrollHeight <= paper.clientHeight) low = length
    else high = length - 1
  }
  if (reverse) {
    let n = Math.max(0, from - low)
    while (n && n < from && !/\s/u.test(body[n - 1])) n++
    n = skipSpace(body, n)
    if (n >= from) n = Math.max(0, from - low)
    if (/[\uDC00-\uDFFF]/.test(body[n])) n--
    return n
  }
  let next = boundary(body, from, from + low, limit)
  typeset(paper, from, next, chapterIndex)
  paper.scrollTop = 0
  next = skipSpace(body, next)
  return Math.min(body.length, next)
}
function fit() {
  const sheet = el('.sheet')
  if (!sheet) return
  if (doc.graphic) {
    el('.leaves').style.setProperty('--size', graphicZoom * 100 + '%')
    return
  }
  let cursor = at
  for (const paper of sheet.querySelectorAll('article')) {
    paper.style.fontSize = pref.zoom + 'px'
    if (cursor >= doc.body.length) paper.replaceChildren()
    else cursor = measure(paper, cursor)
  }
  end = cursor
}
async function go(n) {
  stop()
  if (doc.graphic) {
    const page = Math.min(Math.max(0, n), doc.pages - 1)
    doc = await call('page', { id: book.id, page: page + 1, spread: pref.spread })
    if (doc.warning) notice(doc.warning)
    at = doc.at
  } else movePosition(n)
  render()
  delayedSave()
}
async function turn(direction) {
  if (doc.graphic) {
    const delta = pref.spread && (direction < 0 || doc.graphicNext) ? 2 : 1
    if (direction > 0 && at + delta >= doc.pages) return notice('Конец книги')
    if (direction < 0 && !at) return
    return go(at + direction * delta)
  }
  if (direction === 1) {
    if (end >= doc.body.length) return notice('Конец книги')
    historyPages.push(at)
    return go(end)
  }
  if (!at) return
  if (historyPages.length) return go(historyPages.pop())
  let prev = at
  for (const paper of el('.sheet').querySelectorAll('article')) {
    if (prev <= 0) break
    prev = measure(paper, prev, true)
  }
  return go(prev)
}
function zoom(n) {
  if (doc.graphic) graphicZoom = Math.min(3, Math.max(1, Math.round((graphicZoom + n * 0.1) * 10) / 10))
  else pref.zoom = Math.min(48, Math.max(14, pref.zoom + n))
  historyPages = []
  theme()
  fit()
}

function speedReader() {
  root.innerHTML = `<div class="deck">
 <div class="spread bookline"><div class="row">${button('back', '', 'back', '', 'Вернуться к тексту · Esc')}<b class="truncate">${esc(book.title)}</b></div>
 <div class="row"><span class="cap">Скорочтение</span>${button('chapter', 'Главы', 'menu') + button('bookmark', '', 'badge', '', 'Закладка') + focusButtons()}</div></div>
 <div class="focusWord"><div class="context" id="before"></div>
 <button id="word" data-a="run" aria-label="Читать или приостановить"><span></span><b></b><span></span></button>
 <div class="context" id="after"></div></div>
 <div class="range">
 <div class="spread"><b id="heading" class="truncate"></b><small id="where"></small></div>
 <input type="range" min="0" max="${doc.body.length - 1}" id="seekWord" aria-label="Позиция в книге">
 <div class="row controls">${button('step:-1', '', 'back', 'outline', 'Предыдущее слово')}<button id="run" class="leader" data-a="run">${icon('play')}Читать</button>${button('step:1', '', 'next', 'outline', 'Следующее слово')}<i class="seam"></i>
 ${button('tempo:-20', '−', '', 'outline', 'Медленнее')}<span class="counter" id="tempo"></span>${button('tempo:20', '+', '', 'outline', 'Быстрее')}</div></div></div>${recover()}`
  el('#seekWord').oninput = (e) => {
    stop()
    movePosition(+e.target.value)
    showWord()
    delayedSave()
  }
  showWord()
}
function showWord() {
  const text = doc.body
  while (at > 0 && !/\s/.test(text[at - 1]) && !/\s/.test(text[at])) at--
  const re = /\S+/gu
  re.lastIndex = at
  let m = re.exec(text)
  if (!m) {
    const rest = text.trimEnd()
    at = Math.max(0, rest.length - 1)
    if (!rest) return
    return showWord()
  }
  at = m.index
  end = re.lastIndex
  const v = Array.from(m[0]),
    mid = Math.min(6, Math.floor(v.length / 3))
  const target = el('#word')
  target.style.fontSize = 'min(82px,' + Math.min(6.6, 64 / (v.length - mid + 1)) + 'vw)'
  target.children[0].textContent = v.slice(0, mid).join('')
  target.children[1].textContent = v[mid]
  target.children[2].textContent = v.slice(mid + 1).join('')
  el('#before').textContent = text
    .slice(Math.max(0, at - 150), at)
    .trim()
    .split(/\s+/)
    .slice(-6)
    .join(' ')
  el('#after').textContent = text
    .slice(end, end + 150)
    .trim()
    .split(/\s+/)
    .slice(0, 6)
    .join(' ')
  el('#where').textContent = pct() + '%'
  el('#heading').textContent = doc.chapters[chapter()][0]
  el('#tempo').textContent = pref.wpm + ' сл/мин'
  el('#seekWord').value = at
}
function step(n) {
  if (n < 0) {
    let i = at
    while (i > 0 && /\s/.test(doc.body[i - 1])) i--
    movePosition(i - 1)
  } else {
    while (end < doc.body.length && /\s/.test(doc.body[end])) end++
    if (end >= doc.body.length) {
      stop()
      delayedSave()
      notice('Конец книги')
      return false
    }
    movePosition(end)
  }
  showWord()
  if (!wordTimer) delayedSave()
  else if (Date.now() - clock >= 4000) saveBook().catch(report)
  return true
}
function run() {
  if (wordTimer) {
    stop()
    delayedSave()
    return
  }
  el('#run').innerHTML = icon('pause') + 'Пауза'
  const advance = () => {
    const factor = /[.!?…]$/.test(doc.body[end - 1]) ? 1.7 : /[,:;]$/.test(doc.body[end - 1]) ? 1.3 : 1
    wordTimer = setTimeout(
      () => {
        if (step(1)) advance()
      },
      (60000 * factor) / pref.wpm,
    )
  }
  advance()
}
let sound = { tracks: [], folders: [], index: 0, rate: 100 },
  audio = new Audio(),
  audioClock = 0
const current = () => sound.tracks[sound.index]
const stamp = (s) => {
  const t = Math.floor(s || 0)
  return [Math.floor(t / 3600), Math.floor(t / 60) % 60, t % 60]
    .slice(t < 3600 ? 1 : 0)
    .map((n) => String(n).padStart(2, '0'))
    .join(':')
}
function loadAudio(data) {
  stop()
  audio.pause()
  sound = data
  mode = 'audio'
  title('Аудиокниги')
  more?.disconnect()
  slim = false
  theme()
  playFile(false)
}
function playFile(start) {
  audio.pause()
  audio = new Audio()
  const player = audio,
    t = current()
  listenPane()
  if (!t) return
  audio.onloadedmetadata = () => {
    if (player !== audio) return
    if (t.time > 0 && t.time < audio.duration - 0.1) audio.currentTime = t.time
    audio.playbackRate = sound.rate / 100
    showAudio()
  }
  audio.ontimeupdate = () => {
    if (player !== audio || mode !== 'audio') return
    showAudio()
    if (!audio.paused && Date.now() - audioClock > 5000) saveTrack().catch(report)
  }
  audio.onplay = audio.onpause = showAudio
  audio.onended = async () => {
    if (player !== audio || mode !== 'audio') return
    try {
      await saveTrack()
      if (sound.index + 1 < sound.tracks.length) {
        sound.index++
        playFile(true)
      }
    } catch (e) {
      report(e)
    }
  }
  audio.onerror = () => {
    if (player === audio && mode === 'audio') notice('Проверьте доступ к файлу и поддержку аудиоформата.')
  }
  audio.src = t.src
  if (start) audio.play().catch(report)
}
async function saveTrack(mark = false) {
  const t = current()
  if (!t || mode !== 'audio') return
  audioClock = Date.now()
  if (audio.readyState) t.time = audio.ended ? 0 : audio.currentTime
  const result = await call('listen', {
    index: sound.index,
    time: t.time || 0,
    rate: sound.rate,
    mark,
    src: t.src,
  })
  t.marks = result.marks
}
function listenPane() {
  const t = current()
  root.innerHTML = `<div class="deck"><div class="spread bookline"><div class="row">${button('back', '', 'back', '', 'К библиотеке')}<b>Аудиокниги</b></div>
 <div class="row">${button('sounds', 'Файлы', 'plus', 'outline') + button('audioFolder', 'Папка', 'folder') + button('scanAudio', '', 'recent', 'outline', 'Обновить папки · F5') + button('queue', 'Дорожки', 'menu') + focusButtons()}</div></div>
 ${
   t
     ? `<div class="listenPane"><div class="cover"><div class="fallback" style="--h:163">${icon('phones')}<strong>Аудиокнига</strong></div></div>
 <div class="set"><div class="cap accent">Дорожка ${sound.index + 1} из ${sound.tracks.length}</div><h1>${esc(t.name)}</h1>
 <div class="soft tagline">Сохранение позиции · автоматически</div>
 <input type="range" min="0" max="1" step=".1" value="0" id="seekAudio" aria-label="Позиция воспроизведения">
 <div class="spread"><b id="elapsed"></b><small id="length"></small></div>
 <div class="row controls">${button('track:-1', '', 'back', 'outline', 'Предыдущая дорожка') + button('seek:-15', '−15 с', '', 'outline') + button('listen', 'Слушать', 'play', 'leader') + button('seek:15', '+15 с', '', 'outline') + button('track:1', '', 'next', 'outline', 'Следующая дорожка')}</div>
 <div class="row controls">${button('rate:-10', '−', '', 'outline', 'Медленнее')}<span id="rate" class="counter"></span>${button('rate:10', '+', '', 'outline', 'Быстрее') + button('flag', '', 'badge', 'outline', 'Поставить закладку') + button('flags', 'Метки')}</div>
 </div></div>`
     : `<div class="welcome"><h2>Слушайте с того места, где остановились</h2><p>Добавьте дорожки или целую папку. Для поиска новых файлов нажмите F5.</p>${button('audioFolder', 'Выбрать папку', 'folder', 'on')}</div>`
 }
 <div class="spread afoot"><div class="row">${icon('phones')}<span id="soundStatus" role="status"></span></div><small>Пробел · пауза &nbsp; ← → · 15 секунд</small></div></div>${recover()}`
  if (t) {
    el('#seekAudio').onchange = (e) => {
      audio.currentTime = +e.target.value
      saveTrack().catch(report)
    }
    showAudio()
  }
}
function showAudio() {
  const s = el('#seekAudio')
  if (!s) return
  s.max = Number.isFinite(audio.duration) ? audio.duration : 1
  if (!s.matches(':active')) s.value = audio.readyState ? audio.currentTime : current().time || 0
  el('#elapsed').textContent = stamp(audio.readyState ? audio.currentTime : current().time)
  el('#length').textContent = stamp(+s.max > 1 ? audio.duration : 0)
  el('#rate').textContent = (sound.rate / 100).toFixed(1) + ' ×'
  el('#soundStatus').textContent = audio.paused ? 'На паузе' : 'Воспроизведение'
  el('[data-a="listen"]').innerHTML = audio.paused ? icon('play') + 'Слушать' : icon('pause') + 'Пауза'
}
function render() {
  theme()
  if (mode === 'reader') reader()
  if (mode === 'speed') speedReader()
  if (mode === 'library') library()
  if (mode === 'audio') listenPane()
}

function searchText() {
  dialog(
    'Поиск в книге',
    '<input id="find" type="search" placeholder="Слово или фраза"><div class="found"></div>',
  )
  const input = el('#find')
  input.focus()
  input.oninput = () => {
    const q = input.value
      .trim()
      .replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
      .replace(/[её]/gi, '[её]')
    const re = new RegExp(q, 'giu')
    let html = ''
    for (let j = 0; q && j < 100; j++) {
      const result = re.exec(doc.body)
      if (!result) break
      const i = result.index
      html += button('go:' + i, esc(doc.body.slice(Math.max(0, i - 24), re.lastIndex + 60)))
    }
    el('.found').innerHTML = html || (q ? '<p>Совпадений нет</p>' : '')
  }
}
function notes() {
  dialog(
    'Закладки и заметки',
    '<input id="note" maxlength="4000" placeholder="Заметка в текущем месте">' +
      button('note', 'Сохранить заметку', 'plus', 'outline') +
      [...doc.marks]
        .sort((a, b) => a.at - b.at)
        .map((m) =>
          button(
            'go:' + m.at,
            esc(m.note || m.title || m.excerpt || 'Закладка'),
            'badge',
            m.at === at ? 'on' : '',
          ),
        )
        .join(''),
  )
  el('#note').value = doc.marks.find((m) => m.at === at && m.own)?.note || ''
}
async function act(action) {
  const [a, arg] = action.split(':'),
    n = Number(arg)
  const paletteScroll = modal.open ? el('dialog .stack').scrollTop : 0
  if (modal.open && !['skin', 'palette', 'appearance', 'fx', 'applyColors'].includes(a)) modal.close()
  switch (a) {
    case 'quit':
      return post('exit')
    case 'close':
      return
    case 'releases':
      return post('releases')
    case 'rail':
      if (!narrow.matches) {
        pref.rail = !pref.rail
        theme()
        el('#desk').classList.toggle('collapsed', !pref.rail)
        const toggle = el('[data-a="rail"]')
        toggle.title = pref.rail ? 'Свернуть панель' : 'Показать панель'
        toggle.setAttribute('aria-label', toggle.title)
        toggle.setAttribute('aria-expanded', String(pref.rail))
        return
      }
      return dialog(
        'Библиотека',
        sidebar() + button('prefs', 'Оформление', 'palette') + button('help', 'Справка', 'help'),
      )
    case 'help':
      return dialog(
        'Клавиши',
        `<p>F5 · пересканировать папки<br>⌘ / Ctrl + O · открыть книги<br>F11 · на весь экран &nbsp; H · панели<br>W · вид библиотеки &nbsp; Esc · вернуться</p>
   <p>Книга · ← →, колесо или смахивание двумя пальцами для листания. D · разворот, B · закладка, ⌘ / Ctrl + F · поиск, R · скорочтение. Сведение и разведение пальцев меняет масштаб.</p>
   <p>Скорочтение и аудио · пробел запускает или ставит на паузу, −/+ меняют темп.</p>${button('releases', 'Обновления на GitHub', 'recent', 'outline')}`,
      )
    case 'prefs':
      return preferences()
    case 'applyColors':
      setColors()
      el('dialog .stack').scrollTop = paletteScroll
      return
    case 'skin':
    case 'appearance':
    case 'palette':
    case 'fx':
      if (a === 'fx') pref.fx = !pref.fx
      else pref[a] = n
      if (a === 'skin') pref.palette = [0, 14, 15][n]
      if (a === 'appearance' && !palettes[pref.palette]?.[1]) pref.palette = 0
      theme()
      if (mode === 'reader') fit()
      preferences()
      if (a === 'palette' && n === palettes.length) el('#paint').scrollIntoView({ block: 'center' })
      else el('dialog .stack').scrollTop = paletteScroll
      el(`dialog [data-a="${action}"]`)?.focus({ preventScroll: true })
      return
    case 'group':
      if (n === 3 || n === 4) {
        const list = facets(n)
        return dialog(
          groups[n],
          list.map((k, i) => button((n === 3 ? 'author:' : 'collection:') + i, esc(k))).join('') ||
            '<p>В библиотеке ещё нет данных</p>',
        )
      }
      group = n
      directoryHistory = []
      directory = ''
      author = ''
      chosen = 0
      return library()
    case 'author':
    case 'collection':
      group = a === 'author' ? 3 : 4
      author = facets(group)[n]
      chosen = 0
      return library()
    case 'dir':
      if (!entries[n]?.dir) return
      directoryHistory.push(directory)
      directory = entries[n].dir
      chosen = 0
      return library()
    case 'up':
      directory = directoryHistory.pop() || ''
      chosen = 0
      return library()
    case 'layout':
      pref.layout = n
      library()
      el(`[data-a="layout:${n}"]`).focus({ preventScroll: true })
      return
    case 'clear':
      fmt = group = chosen = 0
      query = author = ''
      return library()
    case 'rapid':
      return open(arg, true)
    case 'open':
      chosen = Math.max(
        0,
        entries.findIndex((b) => b.id === arg),
      )
      return open(arg)
    case 'add':
      return dialog(
        'Добавить',
        button('books', 'Книги', 'book') +
          button('folder', 'Папку книг', 'folder') +
          button('sounds', 'Аудиокниги', 'phones') +
          button('audioFolder', 'Папку аудиокниг', 'folder') +
          '<small>Оригиналы останутся на месте. Подключённые папки можно обновлять по F5.</small>',
      )
    case 'sources':
      return dialog(
        'Папки книг',
        button('folder', 'Добавить папку', 'plus', 'on') +
          (folders.length ? button('refresh', 'Обновить все · F5', 'recent') : '') +
          folders
            .map((f, i) => '<small>' + esc(f) + '</small>' + button('forget:' + i, 'Исключить из обновления'))
            .join('') +
          '<p>Исключение папки сохраняет книги и закладки.</p>',
      )
    case 'forget':
      await accept(await call('forget', { folder: folders[n] }))
      return act('sources')
    case 'books':
    case 'folder':
    case 'refresh':
    case 'sounds':
    case 'audioFolder':
    case 'scanAudio':
      return scan(a)
    case 'back':
      if (mode === 'speed') return act('speed')
      stop()
      audio.pause()
      await saveActive()
      await accept(await call('library'))
      scrollTo(0, scroll)
      return
    case 'full':
      return post('full')
    case 'slim':
      slim = !slim
      theme()
      if (mode === 'reader') fit()
      return
    case 'chapter':
      return dialog(
        'Оглавление',
        doc.chapters
          .map(([title, pos], i) => button('go:' + pos, esc(title), '', i === chapter() ? 'on' : ''))
          .join(''),
      )
    case 'search':
      return searchText()
    case 'go':
      historyPages = []
      return go(n)
    case 'spread': {
      const wasSpread = pref.spread
      pref.spread = !wasSpread
      historyPages = []
      try {
        if (doc.graphic) await go(at)
        else render()
      } catch (error) {
        pref.spread = wasSpread
        theme()
        throw error
      }
      return
    }
    case 'font':
      return dialog(
        doc.graphic ? 'Масштаб страниц' : 'Размер текста',
        `<div class="toolbar">${button('zoom:-2', '−', '', 'outline', 'Уменьшить')}<b>${doc.graphic ? Math.round(graphicZoom * 100) + '%' : pref.zoom + ' px'}</b>${button('zoom:2', '+', '', 'outline', 'Увеличить')}</div>`,
      )
    case 'zoom':
      zoom(n)
      return act('font')
    case 'marks':
      return notes()
    case 'bookmark': {
      const existing = doc.marks.find((m) => m.at === at && m.own)
      if (existing?.note)
        return dialog(
          'Удалить закладку с заметкой?',
          '<p>' +
            esc(existing.note) +
            '</p>' +
            button('remove', 'Удалить') +
            button('close', 'Отмена', '', 'on'),
        )
      await saveBook(true)
      render()
      return notice(existing ? 'Закладка снята' : 'Закладка добавлена')
    }
    case 'remove':
      await saveBook(true)
      render()
      return
    case 'note': {
      const note = el('#note').value.trim()
      if (!note) return notice('Введите текст заметки')
      await saveBook(true, note)
      render()
      return notice('Заметка сохранена')
    }
    case 'prev':
    case 'next':
      return turn(a === 'next' ? 1 : -1)
    case 'speed':
      stop()
      historyPages = []
      if (mode === 'speed') slim = false
      mode = mode === 'reader' ? 'speed' : 'reader'
      render()
      delayedSave()
      return
    case 'run':
      return run()
    case 'step':
      stop()
      step(n)
      return
    case 'tempo':
      pref.wpm = Math.max(60, Math.min(1200, pref.wpm + n))
      theme()
      showWord()
      return
    case 'audio':
      await saveActive()
      loadAudio(await call('sound'))
      return
    case 'queue':
      return dialog(
        'Дорожки',
        sound.tracks
          .map((t, i) => button('file:' + i, esc(t.name), 'phones', i === sound.index ? 'on' : ''))
          .join('') || button('sounds', 'Добавить файлы', 'plus'),
      )
    case 'track':
    case 'file': {
      const i = a === 'track' ? sound.index + n : n
      if (!sound.tracks[i]) return
      const playing = !audio.paused
      audio.pause()
      await saveTrack()
      sound.index = i
      playFile(playing)
      return saveTrack()
    }
    case 'listen':
      if (audio.paused) return audio.play()
      audio.pause()
      return saveTrack()
    case 'rate':
      sound.rate = Math.max(50, Math.min(300, sound.rate + n))
      audio.playbackRate = sound.rate / 100
      showAudio()
      return saveTrack()
    case 'flag':
      await saveTrack(true)
      return notice('Закладка · ' + stamp(audio.currentTime))
    case 'flags':
      return dialog(
        'Метки дорожки',
        (current().marks || []).map((t) => button('time:' + t, stamp(t), 'badge')).join('') ||
          button('flag', 'Добавить закладку', 'badge'),
      )
    case 'time':
    case 'seek':
      audio.currentTime = Math.max(0, Math.min(audio.duration || 0, a === 'time' ? n : audio.currentTime + n))
      showAudio()
      return saveTrack()
  }
}
let busy = false
async function dispatch(a) {
  if (busy) return
  busy = true
  try {
    await act(a)
  } catch (e) {
    report(e)
  } finally {
    busy = false
  }
}
document.onclick = (e) => {
  const b = e.target.closest('button[data-a]')
  if (b) {
    dispatch(b.dataset.a)
  }
}
document.onkeydown = (e) => {
  let k = /^Key[A-Z]$/.test(e.code) ? e.code[3].toLowerCase() : e.key.toLowerCase(),
    a = ''
  if (modal.open) {
    if (k === 'enter' && e.target.id === 'note') {
      e.preventDefault()
      dispatch('note')
    }
    return
  }
  if ((e.metaKey || e.ctrlKey) && k === 'q') {
    e.preventDefault()
    window.finish()
    return
  }
  if ((e.metaKey || e.ctrlKey) && k === 'o') a = 'books'
  else if ((e.metaKey || e.ctrlKey) && k === 'f') {
    if (mode === 'library') {
      e.preventDefault()
      el('#query').focus()
      return
    }
    if (mode === 'reader' && doc.body) a = 'search'
  } else if (e.target.tagName === 'SELECT') return
  else if (k === 'escape' && mode === 'speed') a = 'speed'
  else if (e.target.tagName === 'INPUT') {
    if (k === 'escape') {
      e.preventDefault()
      e.target.blur()
    } else if (k === 'enter' && e.target.id === 'query' && entries.length) {
      e.preventDefault()
      selectedBook()
    }
    return
  } else if (
    e.metaKey ||
    e.ctrlKey ||
    e.altKey ||
    (['enter', ' '].includes(k) && e.target.tagName === 'BUTTON')
  )
    return
  else if (k === 'f11') a = 'full'
  else if (mode === 'library') {
    if (k === 'f5') a = 'refresh'
    if (k === 'w') a = 'layout:' + ((pref.layout + 1) % 3)
    if ((k === 'escape' || k === 'backspace') && group === 5 && directory) a = 'up'
    if (k === 'r' || k === 'enter') {
      e.preventDefault()
      return selectedBook(k === 'r')
    }
    if (k.startsWith('arrow') && entries.length) {
      e.preventDefault()
      const cols = getComputedStyle(el('.shelf')).gridTemplateColumns.split(' ').length
      chosen += { arrowleft: -1, arrowright: 1, arrowup: -cols, arrowdown: cols }[k] || 0
      chosen = Math.max(0, Math.min(entries.length - 1, chosen))
      if (chosen >= rendered) showMore()
      el('.tile.focus')?.classList.remove('focus')
      const target = el('.shelf').children[chosen]
      target.classList.add('focus')
      target.focus({ preventScroll: true })
      target.scrollIntoView({ block: 'nearest' })
      return
    }
  } else if (k === 'escape') a = slim ? 'slim' : 'back'
  else if (k === 'h') a = 'slim'
  else if (mode === 'audio') {
    if (k === 'f5') a = 'scanAudio'
    else if (current())
      a = {
        ' ': 'listen',
        arrowleft: 'seek:-15',
        arrowright: 'seek:15',
        b: 'flag',
        '+': 'rate:10',
        '-': 'rate:-10',
      }[k]
  } else if (k === 'b') a = 'bookmark'
  else if (k === 'r' && doc.body) a = 'speed'
  else if (mode === 'reader')
    a = {
      d: 'spread',
      arrowleft: 'prev',
      arrowup: 'prev',
      pageup: 'prev',
      arrowright: 'next',
      arrowdown: 'next',
      pagedown: 'next',
      ' ': 'next',
    }[k]
  else if (mode === 'speed')
    a = { ' ': 'run', arrowleft: 'step:-1', arrowright: 'step:1', '+': 'tempo:20', '-': 'tempo:-20' }[k]
  if (a) {
    e.preventDefault()
    dispatch(a)
  }
}
// A trackpad delivers dozens of inertial wheel events for a single swipe.
// Leave native scrolling alone in dialogs, the library and zoomed documents.
let wheelAt = -Infinity,
  wheelSum = 0,
  wheelLock = false
let pinch = 0,
  pinching = false
const gestureAllowed = () => !modal.open && !busy && (mode === 'reader' || mode === 'speed')
const sizeValue = () => (doc.graphic ? graphicZoom * 10 : pref.zoom)
document.addEventListener(
  'wheel',
  (e) => {
    if (!gestureAllowed() || e.target.closest?.('input,select,dialog')) return
    const dx = e.deltaX,
      dy = e.deltaY
    const delta = Math.abs(dx) > Math.abs(dy) ? dx : dy
    if (mode === 'reader' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault()
      if (!pinching && dy) zoom(-Math.sign(dy))
      return
    }
    if (mode === 'reader' && doc.graphic && graphicZoom > 1) return
    const area = e.target.closest?.('article')
    if (
      area &&
      Math.abs(dx) < Math.abs(dy) &&
      (dy > 0 ? area.scrollTop + area.clientHeight + 1 < area.scrollHeight : area.scrollTop > 0)
    )
      return
    if (!delta || pinching) return
    e.preventDefault()
    const now = performance.now()
    if (now - wheelAt > 165 || Math.sign(wheelSum) !== Math.sign(delta) || e.deltaMode !== 0) {
      wheelSum = 0
      wheelLock = false
    }
    wheelAt = now
    wheelSum += delta
    if (wheelLock || (!e.deltaMode && Math.abs(wheelSum) < 28)) return
    wheelLock = true
    const direction = Math.sign(delta)
    dispatch(mode === 'reader' ? (direction < 0 ? 'prev' : 'next') : 'step:' + direction)
  },
  { passive: false },
)
for (const name of ['gesturestart', 'gesturechange', 'gestureend']) {
  document.addEventListener(
    name,
    (e) => {
      if (name === 'gestureend') pinching = false
      if (!gestureAllowed() || mode !== 'reader') return
      e.preventDefault()
      if (name === 'gesturestart') {
        pinch = sizeValue()
        pinching = true
      } else if (name === 'gesturechange' && pinching) {
        const change = Math.round(pinch * e.scale) - sizeValue()
        if (change) zoom(change)
      }
    },
    { passive: false },
  )
}
window.addEventListener('resize', () => {
  if (mode === 'reader') {
    fit()
    historyPages = []
  }
})
narrow.addEventListener('change', () => {
  if (mode === 'library') library()
})

window.beforeDrop = async () => {
  stop()
  audio.pause()
  try {
    await saveActive()
    showProgress({ stage: 'Подготовка' })
    post('take')
  } catch (e) {
    post('cancelDrop')
    report(e)
  }
}
window.finish = async () => {
  stop()
  audio.pause()
  try {
    await saveActive()
    post('exit')
  } catch (e) {
    dialog(
      'Не удалось сохранить позицию',
      '<p>' +
        esc(e.message) +
        '</p>' +
        button('quit', 'Закрыть без сохранения') +
        button('close', 'Вернуться', '', 'on'),
    )
  }
}
async function init() {
  try {
    await accept(await call('library'))
  } catch (e) {
    library()
    report(e)
  }
  post('ready')
}
init()
