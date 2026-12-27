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
  settings: 'M10 2h4l.5 2.4 2 .9 2.1-1.2 2.8 3-1.3 2 .7 1.8L23 11v3l-2.5.6-.8 1.8 1.1 2-2.7 2.6-2.1-1.3-2 .8-.4 2H10l-.6-2.3-1.9-.8-2 1.1L3 18l1.2-2.2-.8-1.9L1 13.5v-3L3.5 10l.9-2-1.3-2 2.7-2.6 2 1.3 1.7-.6ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0',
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
const typeDefaults = {
  zoom: 21,
  leading: 150,
  paragraph: 10,
  indent: 0,
  margin: 30,
  top: 20,
  bottom: 20,
  heading: 130,
  family: 0,
  justify: false,
  hyphens: false,
  center: false,
  edges: 20,
}
const typeFields = [
  ['zoom', 'Размер шрифта', 14, 48, 1, 'пкс'],
  ['leading', 'Межстрочный интервал', 110, 210, 5, '%'],
  ['paragraph', 'Между абзацами', 0, 36, 1, 'пкс'],
  ['indent', 'Красная строка', 0, 80, 2, 'пкс'],
  ['margin', 'Поля по бокам', 0, 96, 2, 'пкс'],
  ['top', 'Верхнее поле', 0, 72, 2, 'пкс'],
  ['bottom', 'Нижнее поле', 0, 72, 2, 'пкс'],
  ['heading', 'Размер заголовков', 100, 180, 5, '%'],
  ['edges', 'Листание по краям', 0, 30, 1, '%'],
]
// Only the font explicitly chosen in Aa is retained. A WebView without
// persistent storage can still load its bytes for the current session.
let localFace = null,
  localName = '',
  fontReady = false
async function fontData(update) {
  const db = await new Promise((resolve, reject) => {
    const request = indexedDB.open('omni-book-font', 1)
    request.onupgradeneeded = () => request.result.createObjectStore('fonts')
    request.onerror = request.onblocked = () => reject(Error('Font storage unavailable'))
    request.onsuccess = () => resolve(request.result)
  })
  try {
    return await new Promise((resolve, reject) => {
      const reading = update === undefined
      const tx = db.transaction('fonts', reading ? 'readonly' : 'readwrite')
      const store = tx.objectStore('fonts')
      const request = reading
        ? store.get('local')
        : update
          ? store.put(update, 'local')
          : store.delete('local')
      tx.oncomplete = () => resolve(request.result)
      tx.onabort = tx.onerror = () => reject(tx.error)
    })
  } finally {
    db.close()
  }
}
async function setLocalFace(value) {
  if (!value) return
  const face = await new FontFace('BookLocal', value.bytes).load()
  if (localFace) document.fonts.delete(localFace)
  document.fonts.add(face)
  localFace = face
  localName = value.name
}
async function pickFont(file) {
  if (!file) return
  const status = el('#fontStatus')
  if (!/\.(ttf|otf)$/iu.test(file.name) || !file.size || file.size > 16 * 1024 * 1024) {
    status.textContent = 'Выберите файл TTF или OTF до 16 МБ.'
    return
  }
  let font
  try {
    font = { name: file.name, bytes: await file.arrayBuffer() }
    await setLocalFace(font)
  } catch {
    status.textContent = 'Не удалось прочитать шрифт. Проверьте файл.'
    return
  }
  pref.family = 5
  historyPages = []
  theme()
  if (mode === 'reader') fit()
  if (status.isConnected) typography()
  try {
    await fontData(font)
  } catch {
    if (el('#fontStatus'))
      el('#fontStatus').textContent = 'Хранилище недоступно. Шрифт действует до закрытия окна.'
  }
}

function typography() {
  const layouts = ['Прокрутка', 'Страница', 'Разворот']
  const active = pref.flow ? 0 : pref.spread ? 2 : 1
  const options =
    [
      'С засечками',
      'Системный',
      'Без засечек',
      'Моноширинный',
      'JetBrains Mono',
      ...(localFace ? [localName] : []),
    ]
      .map(
        (name, i) =>
          '<option value="' +
          i +
          '"' +
          (pref.family === i ? ' selected' : '') +
          '>' +
          esc(name) +
          '</option>',
      )
      .join('') + (localFace ? '<option value="forget">Забыть свой шрифт</option>' : '')
  const sliders = typeFields.map(
    ([field, label, min, max, step]) =>
      '<label>' +
      label +
      '<input type="range" min="' +
      min +
      '" max="' +
      max +
      '" step="' +
      step +
      '" value="' +
      pref[field] +
      '" data-field="' +
      field +
      '"><output></output></label>',
  )
  const toggle = (field, name) =>
    '<label><input type="checkbox" data-field="' +
    field +
    '"' +
    (pref[field] ? ' checked' : '') +
    '>' +
    name +
    '</label>'
  const inBook = ['reader', 'speed'].includes(mode) && doc.body
  const attached = ['reader', 'speed'].includes(mode) && doc.graphic
  settingsWindow(
    'reading', 'Текст и чтение',
    (inBook
      ? '<label class="setting-check"><input id="bookProfile" type="checkbox"' +
        (profile ? ' checked' : '') + '>Свои параметры для этой книги</label>'
      : '') +
      (attached ? '<p>Параметры текста применяются при чтении текстовых книг.</p>' :
        '<div class="reading-modes tabs">' + tabs('reading', layouts, active) + '</div>') +
      '<div class="typography"><div class="typeface"><label for="fontFamily">Шрифт</label><select id="fontFamily" data-field="family">' +
      options +
      '</select>' +
      '<button id="chooseFont" title="Открыть свой шрифт TTF или OTF" aria-label="Открыть свой шрифт TTF или OTF">' +
      icon('folder') +
      '</button>' +
      '<input type="file" id="fontFile" accept=".ttf,.otf" hidden></div><div id="fontStatus" role="status"></div>' +
      sliders.slice(0, 4).join('') +
      '<div class="type-checks">' +
      toggle('justify', 'По ширине') +
      toggle('hyphens', 'Переносы слов') +
      '</div>' +
      '<h3>Поля и заголовки</h3>' +
      sliders.slice(4, 8).join('') +
      '<div class="type-checks">' +
      toggle('center', 'Заголовки по центру') +
      '</div>' +
      sliders[8] +
      '</div>' +
      button('resetType', 'Вернуть стандартное оформление', '', 'outline'),
  )
  if (inBook) el('#bookProfile').onchange = (e) => setProfile(e.target.checked)
  const panel = el('.typography')
  const file = el('#fontFile')
  el('#chooseFont').onclick = () => file.click()
  file.onchange = () => {
    pickFont(file.files[0]).catch(report)
    file.value = ''
  }
  const scroller = modal.querySelector('.stack')
  function shade() {
    scroller.classList.toggle(
      'more-below',
      scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop > 2,
    )
  }
  scroller.addEventListener('scroll', shade, { passive: true })
  shade()
  function refresh() {
    for (const [field, , , , , unit] of typeFields) {
      panel.querySelector('[data-field="' + field + '"]').nextElementSibling.value =
        field === 'edges' && !pref[field] ? 'выкл' : pref[field] + ' ' + unit
    }
  }
  refresh()
  panel.oninput = (e) => {
    const input = e.target,
      field = input.dataset.field
    if (!Object.hasOwn(typeDefaults, field)) return
    if (field === 'family' && input.value === 'forget') {
      document.fonts.delete(localFace)
      localFace = null
      localName = ''
      if (pref.family === 5) pref.family = 0
      if (profile?.defaults.family === 5) profile.defaults.family = 0
      historyPages = []
      theme()
      scheduleFit()
      typography()
      fontData(null).catch(() => {
        if (el('#fontStatus')) el('#fontStatus').textContent = 'Локальное хранилище недоступно.'
      })
      return
    }
    pref[field] = input.type === 'checkbox' ? input.checked : Number(input.value)
    historyPages = []
    theme()
    refresh()
    scheduleFit()
  }
}

const storage = {
  skin: 0,
  appearance: 0,
  fx: false,
  glow: true,
  scanlines: true,
  vignette: true,
  start: 0,
  covers: 1,
  resume: true,
  swipe: true,
  pinch: true,
  hideBars: 0,
  layout: 0,
  rail: true,
  spread: false,
  sort: 0,
  flow: true,
  ...typeDefaults,
  wpm: 280,
  custom: ['#f5f2ea', '#fffdf8', '#29261f', '#715634'],
}
try {
  const saved = JSON.parse(localStorage.getItem('omni-book-ui') || '{}')
  if (saved.layout == null && saved.list) saved.layout = 1
  if (saved.appearance == null && saved.dim != null) saved.appearance = saved.dim ? 2 : 1
  for (const [field, max] of Object.entries({
    skin: 2,
    start: 3,
    covers: 2,
    hideBars: 3,
    layout: 2,
    sort: 5,
    appearance: 2,
    palette: palettes.length,
    family: 5,
  })) {
    if (Number.isInteger(saved[field]) && saved[field] >= 0 && saved[field] <= max)
      storage[field] = saved[field]
  }
  // Existing one-page and two-page profiles keep their layout after updating.
  if (typeof saved.spread === 'boolean') storage.flow = false
  for (const field of ['fx', 'glow', 'scanlines', 'vignette', 'resume', 'swipe', 'pinch', 'rail', 'spread', 'flow', 'justify', 'hyphens', 'center']) {
    if (typeof saved[field] === 'boolean') storage[field] = saved[field]
  }
  for (const [key, , min, max] of typeFields) {
    if (Number.isInteger(saved[key]) && saved[key] >= min && saved[key] <= max) storage[key] = saved[key]
  }
  if (Number.isInteger(saved.wpm) && saved.wpm >= 60 && saved.wpm <= 1200) storage.wpm = saved.wpm
  if (
    Array.isArray(saved.custom) &&
    saved.custom.length === 4 &&
    saved.custom.every((c) => /^#[0-9a-f]{6}$/i.test(c))
  )
    storage.custom = saved.custom
} catch {}
const pref = storage
// An active book can override the reading controls without changing the defaults
// used in the library. Keep disabled profiles so switching scope is reversible.
let profile = null, storageUnavailable = false
const readingKeys = [...Object.keys(typeDefaults), 'flow', 'spread', 'wpm']
const readingValues = (source) =>
  Object.fromEntries(readingKeys.map((key) => [key, source[key]]))
const profileKey = (id) => 'omni-book-reading:' + (books.find((b) => b.id === id)?.sourceKey || id)
function loadProfile(id) {
  try {
    const saved = JSON.parse(localStorage.getItem(profileKey(id)))
    if (!saved) return null
    const values = readingValues(saved)
    for (const [k, , min, max] of [...typeFields, ['family', '', 0, 5], ['wpm', '', 60, 1200]]) {
      if (!Number.isInteger(values[k]) || values[k] < min || values[k] > max) return null
    }
    for (const key of ['flow', 'spread', 'justify', 'hyphens', 'center'])
      if (typeof values[key] !== 'boolean') return null
    return { enabled: saved.enabled === true, values }
  } catch {
    return null
  }
}
function useProfile(id, saved) {
  if (profile) Object.assign(pref, profile.defaults)
  profile = null
  if (!saved) return
  profile = { id, defaults: readingValues(pref) }
  Object.assign(pref, saved.values)
  if (fontReady && pref.family === 5 && !localFace) pref.family = 0
}
function setProfile(enable) {
  if (enable) {
    useProfile(book.id, loadProfile(book.id) || { values: readingValues(pref) })
  } else {
    try {
      localStorage.setItem(profileKey(book.id), JSON.stringify({ ...readingValues(pref), enabled: false }))
    } catch {
      storageUnavailable = true
    }
    useProfile(null, null)
  }
  historyPages = []
  render()
  typography()
  el('#bookProfile')?.focus()
}

const settingsPages = {
  general: ['Общие', 'filter'],
  appearance: ['Оформление', 'palette'],
  reading: ['Чтение', 'book'],
  speed: ['Скорочтение', 'tempo'],
  controls: ['Управление', 'layers'],
  help: ['Справка', 'help'],
}
const settingsButton = (text = '') =>
  button('prefs', text, 'settings', '', 'Настройки · ' + (mac ? '⌘,' : 'Ctrl+,'))
const optionCheck = (key, label) =>
  '<label class="setting-check"><input type="checkbox" data-option="' + key + '"' +
  (pref[key] ? ' checked' : '') + '>' + label + '</label>'
const optionChoice = (key, label, labels) =>
  '<label class="setting-choice">' + label + '<select data-option="' + key + '">' +
  labels.map((text, i) => '<option value="' + i + '"' +
    (pref[key] === i ? ' selected' : '') + '>' + text + '</option>').join('') + '</select></label>'
function showStorageWarning() {
  const page = el('dialog .setting-page')
  if (!page || page.querySelector('[role="alert"]')) return
  const warning = document.createElement('p')
  warning.setAttribute('role', 'alert')
  warning.textContent = 'Хранилище недоступно. Изменения действуют до выхода.'
  page.querySelector('.stack').prepend(warning)
}
function settingsWindow(page, heading, content) {
  stop()
  const nav = Object.entries(settingsPages).map(([id, [label, glyph]]) =>
    button('settings:' + id, label, glyph, id === page ? 'on' : ''),
  ).join('')
  modal.dataset.settings = page
  modal.innerHTML =
    '<nav aria-label="Разделы настроек"><h2>Настройки</h2>' + nav + '</nav>' +
    '<div class="setting-page"><div class="spread"><h2>' + heading + '</h2>' +
    button('close', '✕', '', '', 'Закрыть · Esc') + '</div>' +
    '<div class="stack">' + content + '</div></div>'
  if (storageUnavailable) showStorageWarning()
  modal.setAttribute('aria-label', 'Настройки · ' + heading)
  const active = el('dialog nav .on')
  active.setAttribute('aria-current', 'page')
  if (!modal.open) modal.showModal()
  active.focus({ preventScroll: true })
  el('dialog nav').onkeydown = (e) => {
    const items = [...e.currentTarget.querySelectorAll('button')]
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault()
      const delta = e.key === 'ArrowDown' ? 1 : -1
      items[(items.indexOf(e.target) + delta + items.length) % items.length].click()
    }
  }
  el('dialog .stack').onchange = (e) => {
    const key = e.target.dataset.option
    if (!key) return
    pref[key] = e.target.type === 'checkbox' ? e.target.checked : Number(e.target.value)
    theme()
    if (mode === 'library' && key === 'resume') tiles()
  }
}
function settings(page = 'general') {
  if (page === 'speed') return window.readerTools.speedSettings(true)
  if (page === 'appearance') return preferences()
  if (page === 'reading') return typography()
  if (page === 'help') return settingsWindow(
    page, 'Справка',
    '<h3>Программа</h3>' +
      '<p>⌘ / Ctrl + , · настройки<br>⌘ / Ctrl + O · открыть книги<br>F5 · обновить папки<br>W · вид библиотеки<br>F11 · на весь экран<br>Esc · вернуться</p>' +
      '<h3>Чтение</h3>' +
      '<p>A · текст и чтение<br>V · прокрутка<br>D · разворот<br>H · скрыть или вернуть панели<br>B · закладка<br>⌘ / Ctrl + F · поиск<br>R · скорочтение</p>' +
      '<h3>Скорочтение и аудио</h3><p>Пробел · пуск и пауза<br>− / + · темп</p>' +
      button('releases', 'Обновления на GitHub', 'recent', 'outline'),
  )
  if (page === 'controls') return settingsWindow(
    page, 'Управление',
    '<h3>Мышь и трекпад</h3>' +
      optionCheck('swipe', 'Листать горизонтальным жестом') +
      optionCheck('pinch', 'Менять масштаб двумя пальцами') +
      '<p>Ширину зон листания по краям страницы можно изменить в разделе «Чтение».</p>' +
      '<h3>Панели читалки</h3>' +
      optionChoice('hideBars', 'Скрывать при чтении', ['Никогда', 'Через 3 с', 'Через 10 с', 'Через 30 с']) +
      '<p>Движение мыши возвращает панели. Клавиша H скрывает их до следующего нажатия.</p>',
  )
  return settingsWindow(
    'general', 'Общие',
    '<h3>Библиотека</h3>' +
      optionChoice('start', 'При запуске', ['Все книги', 'Продолжаю', 'Папки', 'Последняя книга']) +
      optionChoice('covers', 'Размер обложек', ['Маленькие', 'Средние', 'Крупные']) +
      optionCheck('resume', 'Показывать блок «Продолжить» над обложками') +
      '<h3>Файлы</h3><p>Книги остаются в исходных папках. Чтобы найти новые книги, нажмите F5 в библиотеке.</p>' +
      (mode === 'library' ? button('sources', 'Подключённые папки · ' + folders.length, 'folder', 'outline') : ''),
  )
}

if (!Number.isInteger(pref.palette)) pref.palette = [0, 14, 15][pref.skin] ?? 0
fontData()
  .then(setLocalFace)
  .catch(() => {})
  .then(() => {
    fontReady = true
    if (pref.family === 5 && !localFace) pref.family = 0
    if (profile?.defaults.family === 5 && !localFace) profile.defaults.family = 0
    if (mode === 'reader' && pref.family === 5) scheduleFit()
  })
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
  for (const effect of ['glow', 'scanlines', 'vignette'])
    main.classList.toggle(effect, !!pref.skin && pref.fx && pref[effect])
  main.style.setProperty('--cover-size', [110, 145, 195][pref.covers] + 'px')
  main.style.colorScheme = luminance(paper) < 0.3 ? 'dark' : 'light'
  for (const [k, v] of Object.entries({ paper, panel, text, ink })) main.style.setProperty('--' + k, v)
  try {
    localStorage.setItem('omni-book-ui', JSON.stringify(profile ? { ...pref, ...profile.defaults } : pref))
    if (profile)
      localStorage.setItem(profileKey(profile.id), JSON.stringify({ ...readingValues(pref), enabled: true }))
  } catch {
    storageUnavailable = true
    if (modal.open && modal.dataset.settings) showStorageWarning()
  }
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
  settingsWindow(
    'appearance', 'Оформление',
    '<h3>Стиль интерфейса</h3><div class="row tabs">' +
      tabs('skin', names, pref.skin) +
      '</div>' +
      (pref.skin ? button('fx', 'Эффект экрана · ' + (pref.fx ? 'вкл' : 'выкл'), 'layers', 'outline') : '') +
      (pref.skin && pref.fx ? '<div class="effects">' +
        optionCheck('scanlines', 'Развёртка') + optionCheck('vignette', 'Затемнение краёв') +
        optionCheck('glow', 'Свечение') + '</div>' : '') +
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
  delete modal.dataset.settings
  modal.innerHTML = `<div class="spread"><h2>${esc(title)}</h2>${button('close', '✕', '', '', 'Закрыть')}</div><div class="stack">${content}</div>`
  if (!modal.open) modal.showModal()
  modal.setAttribute('aria-label', title)
}
function cover(b) {
  const color = parseInt(b.id.slice(0, 4), 16) % 360
  return `<span class="cover">${b.cover ? `<img loading="lazy" src="${esc(b.cover)}" alt="">` : `<span class="fallback" style="--h:${color}"><strong>${esc(b.title)}</strong><em>${esc(b.fmt.toUpperCase())}</em></span>`}</span>`
}
const filters = ['Все форматы', 'FB2 и EPUB', 'PDF', 'Текст', 'Комиксы']
const orders = ['Недавние', 'Название', 'Автор', 'Прогресс', 'Серия и номер', 'Дата добавления']
const groups = ['Все книги', 'Продолжаю', 'Закладки', 'Авторы', 'Коллекции', 'Папки', 'Серии']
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
    (a, b) =>
      collation.compare(a.series || '', b.series || '') ||
      collation.compare(a.number || '', b.number || '') ||
      collation.compare(a.title, b.title),
    (a, b) => (b.added || 0) - (a.added || 0) || (a.ordinal || 0) - (b.ordinal || 0),
  ][pref.sort]
  return books
    .filter((b) => {
      if (group === 1 && (!b.last || b.pct >= 100)) return false
      if (group === 2 && !b.marks) return false
      if (group === 3 && b.author !== author) return false
      if (group === 4 && !b.folders.includes(author)) return false
      if (group === 6 && b.series !== author) return false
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
  return [
    ...new Set(
      books.flatMap((b) => (type === 3 ? [b.author] : type === 6 ? [b.series] : b.folders)).filter(Boolean),
    ),
  ].sort(collation.compare)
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
    facets(6).length,
  ]
  return (
    groups
      .map((g, i) =>
        button(
          'group:' + i,
          '<span>' + g + '</span><small>' + counts[i] + '</small>',
          ['box', 'recent', 'badge', 'people', 'layers', 'folder', 'book'][i],
          group === i ? 'chosen' : '',
          g,
        ),
      )
      .join('') + button('audio', '<span>Аудиокниги</span>', 'phones', '', 'Аудиокниги')
  )
}
const select = (id, label, options, selected, k) =>
  `<label class="picker">${icon(k)}<select id="${id}" aria-label="${label}" title="${label}">${options.map((t, i) => `<option value="${i}" ${i === selected ? 'selected' : ''}>${t}</option>`).join('')}</select>${icon('down')}</label>`
const compactRail = matchMedia('(max-width: 940px)')
let expandedSmall = false
function updateRail() {
  const full = compactRail.matches ? expandedSmall : pref.rail
  el('#desk').classList.toggle('collapsed', !full)
  const toggle = el('[data-a="rail"]')
  toggle.title = full ? 'Свернуть панель' : 'Развернуть панель'
  el('#query').placeholder = compactRail.matches ? 'Поиск' : 'Книга или автор'
  toggle.setAttribute('aria-label', toggle.title)
  toggle.setAttribute('aria-expanded', String(full))
}
// Both the top-level window and its embedded document can lose focus. Keep
// the width of a classic scrollbar while hiding it, so tiles never reflow.
window.setBookFocus = (active) => {
  const page = document.documentElement
  if (!active && !page.classList.contains('book-inactive')) {
    page.style.setProperty('--book-gutter', Math.max(0, innerWidth - page.clientWidth) + 'px')
  }
  page.classList.toggle('book-inactive', !active)
}
window.addEventListener('blur', () => window.setBookFocus(false))
window.addEventListener('focus', () => window.setBookFocus(true))
document.addEventListener('visibilitychange', () => window.setBookFocus(!document.hidden && document.hasFocus()))
function library() {
  useProfile(null, null)
  mode = 'library'
  slim = false
  theme()
  title('Библиотека')
  const heading = group === 0 ? 'Библиотека' : groups[group]
  const layouts = ['Обложки', 'Карточки', 'Список без обложек']
  root.innerHTML = `<div class="frame" id="desk"><aside>
    <nav aria-label="Разделы">${sidebar()}</nav><div class="fill"></div><nav>${settingsButton('<span>Настройки</span>')}</nav></aside>
    <section><div class="spread top"><div class="row">${button('rail', '', 'rail')}<h1>${heading}</h1><small id="count"></small></div>
    <div class="titlebar"><label class="panel search">${icon('search')}<input id="query" type="search" aria-label="Поиск" placeholder="Книга или автор"></label>
    ${button('refresh', '', 'refresh', 'outline', 'Обновить папки · F5') + button('add', '<span>Добавить</span>', 'plus', 'primary', 'Добавить')}</div></div>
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
  updateRail()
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
    pref.resume && b && !fmt && !group && !query && pref.layout === 0
      ? `<button class="panel resume" data-a="open:${b.id}">${cover(b)}<div class="fill"><div class="cap">Продолжить</div><h2>${esc(b.title)}</h2><small>${esc(b.author)}</small></div>
 <div class="meter"><div class="spread"><small>${esc(b.fmt.toUpperCase())}</small><b class="stat">${b.pct}%</b></div><div class="track"><i style="width:${b.pct}%"></i></div></div><span class="play">${icon('next')}</span></button>`
      : ''
  let path = ''
  if (group === 5)
    path = `<div class="path row">${directory ? button('up', '', 'back', '', 'На уровень выше') : ''}<span class="truncate" title="${esc(directory)}">${esc(directory || 'По расположению на диске')}</span>${button('sources', 'Источники', 'folder', 'outline')}</div>`
  if (group === 3 || group === 4 || group === 6)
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
let cancelling = 0
function showProgress({ done = 0, total = 0, stage = 'Добавляю книги', token = 0 }) {
  const cancel = el('#cancelImport')
  cancel.hidden = !token
  cancel.disabled = cancelling === token
  cancel.onclick = () => {
    if (!token || cancelling === token) return
    cancelling = token
    cancel.disabled = true
    post('cancelImport', { token })
  }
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
  leaveMode()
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
function leaveMode() {
  stop()
  window.readerTools?.leaving?.()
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
  leaveMode()
  audio.pause()
  const b = books.find((x) => x.id === id)
  if (!b) throw Error('Обновите библиотеку')
  notice('Открываю книгу…', 0)
  const saved = loadProfile(id)
  const config = saved?.enabled ? saved.values : profile?.defaults || pref
  const data = await call('open', { id, spread: config.spread })
  useProfile(id, saved?.enabled ? saved : null)
  more?.disconnect()
  title(b.title)
  if (mode === 'library') scroll = scrollY
  book = b
  replaceDocument(data, speed)
  await saveBook()
}
function replaceDocument(data, speed = false) {
  stop()
  clearTimeout(saver)
  graphicZoom = 1
  notice(data.warning || '')
  doc = data
  end = 0
  at = Math.max(0, Math.min(data.at, (data.body?.length || data.pages) - 1))
  clock = Date.now()
  mode = speed && data.body ? 'speed' : 'reader'
  historyPages = []
  slim = false
  render()
  scrollTo(0, 0)
}
async function saveBook(mark = false, note = '') {
  if (!doc || !['reader', 'speed'].includes(mode)) return
  if (mode === 'reader') el('.sheet.flow')?.onscroll?.()
  clearTimeout(saver)
  const view = doc,
    b = book
  const seconds = Math.floor((Date.now() - clock) / 1000)
  clock += seconds * 1000
  const reply = await call(mark ? 'mark' : 'position', { id: b.id, at, seconds, note })
  if (reply.stale) notice('Место чтения изменилось в другом окне. Откройте книгу заново.')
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
  return Math.max(0, lowerBound(doc.chapters.length, (i) => doc.chapters[i][1] > position) - 1)
}
const focusButtons = () =>
  settingsButton() +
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
function spreadHint() {
  const label = el('.reader .bar b')
  if (!label) return
  label.textContent = 'Для разворота расширьте окно'
  setTimeout(() => {
    if (label.isConnected) label.textContent = book.title
  }, 2400)
}
function wideEnough() {
  return innerWidth >= Math.max(740, pref.zoom * 29)
}
// Keep the sheet geometry fixed so a timeout never changes the reading position.
let panelTimeout
function armPanels() {
  clearTimeout(panelTimeout)
  const area = el('.reader')
  if (!area) return
  area.classList.remove('idle-bars')
  if (!pref.hideBars || slim || modal.open) return
  panelTimeout = setTimeout(() => {
    if (area.isConnected && !modal.open && !slim &&
        !area.querySelector('.bar :focus-visible, .bottom :focus-visible'))
      area.classList.add('idle-bars')
  }, [0, 3000, 10000, 30000][pref.hideBars])
}
modal.addEventListener('close', armPanels)
document.addEventListener('pointermove', () => {
  if (mode === 'reader' && pref.hideBars) armPanels()
})
document.addEventListener('keydown', () => {
  if (mode === 'reader' && pref.hideBars) armPanels()
})
function reader() {
  const g = doc.graphic
  const flow = !g && pref.flow
  const spread = pref.spread && (g ? !!doc.graphicNext : !flow && wideEnough())
  const paired = pref.spread && !flow
  const buttons =
    (g
      ? ''
      : button('chapter', '', 'menu', '', 'Оглавление') +
        button('search', '', 'search', '', 'Поиск в книге') +
        button('speed', '<span>Скорочтение</span>', 'tempo', '', 'Скорочтение · R')) +
    button('bookmark', '', 'badge', doc.marks.some((m) => m.at === at) ? 'on' : '', 'Закладка · B') +
    button('marks', '', 'notes', '', 'Закладки и заметки') +
    button('spread', '', 'book', paired ? 'on' : '', (paired ? 'Одна страница' : 'Разворот') + ' · D') +
    (g
      ? button('font', '', 'magnify', '', 'Масштаб страниц')
      : button('font', 'Aa', '', '', 'Текст и чтение · A')) +
    (window.readerTools?.buttons?.() || '') +
    focusButtons()
  const page = (url, n) =>
    g ? `<img class="page" alt="Страница ${n}" src="${esc(url)}">` : '<article></article>'
  const pageNumber = at + 1 + (spread ? '–' + (at + 2) : '') + ' / ' + doc.pages
  root.innerHTML = `<div class="reader"><div class="spread bar"><div class="row">${button('back', '', 'back', '', 'К библиотеке')}<b class="truncate">${esc(book.title)}</b></div><div class="toolbar">${buttons}</div></div>
    <div class="sheet ${g ? 'graphic' : 'text'} ${spread ? 'pair' : flow ? 'flow' : ''}"><div class="leaves">${page(g, at + 1)}${spread ? page(doc.graphicNext, at + 2) : ''}</div></div>
    <div class="spread bottom">${button('prev', '', 'back', '', 'Назад')}<small class="truncate">${g ? pageNumber : esc(doc.chapters[chapter()][0])}</small>
    <input id="seek" type="range" min="0" max="${(g ? doc.pages : doc.body.length) - 1}" value="${at}" aria-label="Позиция">
    <b class="stat">${pct()}%</b>${button('next', '', 'next', 'on', 'Вперёд')}</div></div>${recover()}`
  el('[data-a="spread"]').setAttribute('aria-pressed', String(paired))
  el('#seek').onchange = (e) => {
    historyPages = []
    go(+e.target.value).catch(report)
  }
  fit()
  armPanels()
  window.readerTools?.ready?.()
  el('.sheet').onclick = (e) => {
    if (e.target.closest?.('button') || !pref.edges || !getSelection().isCollapsed || (g && graphicZoom > 1)) return
    // Dragging a scrollbar or clicking its track is never a page turn.
    if (e.clientX >= e.currentTarget.getBoundingClientRect().left + e.currentTarget.clientWidth) return
    const x = (e.clientX - e.currentTarget.getBoundingClientRect().left) / e.currentTarget.clientWidth
    if (x < pref.edges / 100) dispatch('prev')
    else if (x > 1 - pref.edges / 100) dispatch('next')
  }
}

// Text offsets stay in the original UTF-16 stream. Normalising a space before a
// comma or formatting a list must not move highlights, bookmarks or the cursor.
const joined = /^[,.;:!?…%)\]»”’]/u
const listItem = /^([ \t]*)(?:([-*+•‣▪◦])|(\d{1,6})[.)])[ \t]+(.+)$/u
function lowerBound(length, matches) {
  let lo = 0,
    hi = length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (matches(mid)) hi = mid
    else lo = mid + 1
  }
  return lo
}
// Never turn a pause in dialogue into a bullet. Semantic list items
// from EPUB have their own role and do not depend on these heuristics.
const dialoguePause = /^[ \t]*[-*+][ \t]+(?:…|\.[ \t]*\.|[-*+][-*+ \t]*(?:\n|$))/u
function illustrations(rows) {
  const box = document.createElement('figure')
  box.className = 'book-pictures'
  for (const index of rows) {
    const [, url, description] = doc.images[index]
    const b = document.createElement('button')
    b.dataset.a = 'tool:image-' + index
    b.title = description || 'Увеличить иллюстрацию'
    const img = document.createElement('img')
    img.alt = b.title
    img.src = url
    b.append(img)
    box.append(b)
  }
  return box
}
function typeset(paper, start, stop) {
  const body = doc.body
  const fragment = document.createDocumentFragment()
  let list = null,
    ch = chapter(start)
  const roles = (doc.roleIndex ??= new Map(doc.blocks || []))
  if (!doc.pictureIndex) {
    doc.pictureIndex = new Map()
    for (const [i, [at, src]] of (doc.images || []).entries()) {
      if (!src.startsWith('data:image/png;base64,')) continue
      if (!doc.pictureIndex.has(at)) doc.pictureIndex.set(at, [])
      doc.pictureIndex.get(at).push(i)
    }
  }
  // An ellipsis can open a paragraph or stand alone between scenes.
  const lines = /[^\n]+(?:\n[ \t]*(?!\.[ \t]*\.)(?=[,.;:!?%)\]»”’])[^\n]+)*/gu
  for (const match of body.slice(start, stop).matchAll(lines)) {
    const line = match[0].trimEnd()
    if (!line) continue
    const base = start + match.index
    while (doc.chapters[ch + 1]?.[1] <= base) ch++
    const header = doc.chapters[ch]
    const heading = header[1] === base && line.replace(/^#+\s*/u, '').trim() === header[0]
    const continuation =
      base === start && start > 0 && !/\n[ \t]*$/u.test(body.slice(Math.max(start - 256, 0), start))
    const role = roles.get(base)
    const pictures = doc.pictureIndex.get(base)
    let gallery
    if (pictures) {
      list = null
      gallery = illustrations(pictures)
      fragment.append(gallery)
    }
    const allowList = role ? role === 'list' : !dialoguePause.test(body.slice(base, base + 64))
    const item = !continuation && !heading && allowList && line.match(listItem)
    const raw = item ? item[4] : heading ? header[0] : line
    let element
    if (item) {
      const kind = item[3] ? 'ol' : 'ul'
      if (!list || list.localName !== kind) {
        list = document.createElement(kind)
        fragment.append(list)
      }
      element = document.createElement('li')
      if (item[3]) element.value = Number(item[3])
      element.style.marginLeft = Math.min(item[1].length * 0.5, 4) + 'em'
      list.append(element)
    } else {
      list = null
      element = document.createElement(heading ? 'h2' : 'p')
      if (continuation) element.className = 'continued'
      fragment.append(element)
    }
    if (gallery) element.gallery = gallery
    if (role) element.dataset.role = role
    const gaps = []
    const offset = base + line.length - raw.length
    element.textContent = role === 'code' ? raw : raw.replace(/[ \t\r\n\u00a0]+(?!\.[ \t]*\.)(?=[,.;:!?%)\]»”’])/gu, (space, pos) => {
      gaps.push([offset + pos, space.length])
      return ''
    })
    element.dataset.at = base
    element.dataset.stop = base + line.length
    element.source = { base, offset, gaps, stop: base + line.length }
  }
  paper.replaceChildren(fragment)
}

const fontFamilies = [
  "Georgia, 'Times New Roman', serif",
  'system-ui, sans-serif',
  'Arial, Helvetica, sans-serif',
  'var(--mono)',
  "'JetBrainsMono Nerd Font', 'JetBrains Mono', var(--mono)",
  "'BookLocal', Georgia, serif",
]
function applyTypography(sheet) {
  const style = sheet.style
  style.setProperty('--reading-font', fontFamilies[pref.family])
  style.setProperty('--reading-size', pref.zoom + 'px')
  style.setProperty('--leading', pref.leading / 100)
  style.setProperty('--paragraph', pref.paragraph + 'px')
  style.setProperty('--indent', pref.indent + 'px')
  style.setProperty('--inset', pref.margin + 'px')
  style.setProperty('--top', pref.top + 'px')
  style.setProperty('--bottom', pref.bottom + 'px')
  style.setProperty('--heading-size', pref.heading / 100 + 'em')
  style.setProperty('--heading-align', pref.center ? 'center' : 'left')
  style.setProperty('--align', pref.justify ? 'justify' : 'left')
  const free = sheet.clientHeight - pref.top - pref.bottom
  style.setProperty('--picture-height', Math.max(24, Math.min(440, free * 0.44, free - pref.zoom * 3)) + 'px')
  style.setProperty('--hyphens', pref.hyphens ? 'auto' : 'manual')
}

// A native scrollbar spans the entire book. Each section reserves a measured
// or estimated height. Only nearby sections contain paragraphs, even for long
// books. Filling a section above the reader keeps the same line in place.
function sectionEnds(body) {
  const ends = []
  let from = 0
  while (from < body.length) {
    let n = Math.min(body.length, from + 12000)
    if (n < body.length) {
      const piece = body.slice(from, n)
      const line = piece.lastIndexOf('\n')
      const space = piece.lastIndexOf(' ')
      if (line > 6000) n = from + line + 1
      else if (space > 6000) n = from + space + 1
      if (/[\uDC00-\uDFFF]/.test(body[n])) n++
      while (n < body.length && (joined.test(body[n]) || /\p{Mark}/u.test(body[n]))) n++
    }
    ends.push(n)
    from = n
  }
  return ends
}
function glyphRect(element, i) {
  const text = element.firstChild
  const range = document.createRange()
  const n = Math.min(text.length - 1, Math.max(i, 0))
  range.setStart(text, n)
  range.setEnd(text, n + 1)
  return range.getBoundingClientRect()
}
function offsetAtY(element, y) {
  const { base, offset, gaps } = element.source
  if (y <= element.getBoundingClientRect().top) return base
  // First visible line, measured by the same browser that wrapped the paragraph.
  const i = lowerBound(element.firstChild.length, (n) => glyphRect(element, n).bottom > y)
  if (!i) return base
  // The bottom leading of a paragraph belongs to the following paragraph.
  if (i === element.firstChild.length) return skipSpace(doc.body, element.source.stop)
  let pos = offset + i
  for (const [gap, length] of gaps) if (gap <= pos) pos += length
  return Math.min(element.source.stop - 1, pos)
}
function topAtOffset(element, pos) {
  const { offset, gaps } = element.source
  let n = pos - offset
  for (const [gap, length] of gaps) if (gap < pos) n -= length
  return n <= 0 ? (element.gallery || element).getBoundingClientRect().top : glyphRect(element, n).top
}

function continuous(sheet) {
  const body = doc.body,
    paper = sheet.querySelector('article')
  sheet.onscroll = null
  const ends = (doc.flowEnds ??= sectionEnds(body))
  const sections = ends.map((to, i) => {
    const node = document.createElement('div')
    const from = ends[i - 1] || 0
    return { node, from, to }
  })
  const live = new Set()
  // Stay below the layout engine's scroll-height limit at very large sizes.
  const reserveLimit = Math.floor(16000000 / sections.length)
  const desired = lowerBound(sections.length, (i) => sections[i].to > at)
  function load(i) {
    if (live.has(i)) return
    const { node, from, to } = sections[i]
    node.style.height = ''
    typeset(node, from, to)
    sections[i].rows = node.querySelectorAll('[data-at]')
    live.add(i)
  }
  const contains = (list, pred) => list[Math.min(list.length - 1, lowerBound(list.length, pred))]
  function locate(i) {
    const list = sections[i].rows
    return contains(list, (n) => +list[n].dataset.stop > at)
  }
  function fill(i) {
    for (let n = Math.max(0, i - 1); n <= Math.min(sections.length - 1, i + 1); n++) load(n)
    if (live.size > 9)
      for (const n of live) {
        if (Math.abs(n - i) <= 3) continue
        const node = sections[n].node
        node.style.height = Math.min(reserveLimit, node.getBoundingClientRect().height) + 'px'
        sections[n].rows = null
        node.replaceChildren()
        live.delete(n)
      }
  }
  fill(desired)
  const style = getComputedStyle(paper)
  const line = parseFloat(style.lineHeight)
  const width = Math.max(
    100,
    paper.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
  )
  for (const [i, { node, from, to }] of sections.entries()) {
    if (!live.has(i))
      node.style.height =
        Math.min(reserveLimit, Math.ceil(((to - from) * pref.zoom * 0.57) / width) * line) + 'px'
  }
  paper.replaceChildren(...sections.map((s) => s.node))
  const target = locate(desired)
  const top = () => sheet.getBoundingClientRect().top
  const anchor = target ? topAtOffset(target, at) : sections[desired].node.getBoundingClientRect().top
  sheet.scrollTop += anchor - top()
  let lastY = sheet.scrollTop

  function visibleOffset(y) {
    const group = contains(sections, (n) => sections[n].node.getBoundingClientRect().bottom > y)
    const list = group.rows
    if (!list) return group.from
    const row = contains(list, (n) => list[n].getBoundingClientRect().bottom > y)
    return row ? offsetAtY(row, y) : group.from
  }
  function update() {
    if (!sheet.isConnected || mode !== 'reader' || !pref.flow) return
    const y = top()
    if (Math.abs(sheet.scrollTop - lastY) > 0.5) {
      const i = Math.min(
        sections.length - 1,
        lowerBound(sections.length, (n) => sections[n].node.getBoundingClientRect().bottom > y),
      )
      const here = sections[i].node
      const before = here.getBoundingClientRect().top
      const final = sheet.scrollHeight - sheet.clientHeight - sheet.scrollTop <= 1
      fill(i)
      const shift = here.getBoundingClientRect().top - before
      if (final) sheet.scrollTop = sheet.scrollHeight
      else if (shift) sheet.scrollTop += shift
      lastY = sheet.scrollTop
      if (lastY <= 0) movePosition(0)
      else if (sheet.scrollHeight - lastY - sheet.clientHeight <= 1) movePosition(body.trimEnd().length - 1)
      else movePosition(visibleOffset(y + line * 0.25))
      const seek = el('#seek')
      if (!seek.matches(':active')) seek.value = at
      el('.reader .stat').textContent = pct() + '%'
      el('.reader .bottom small').textContent = doc.chapters[chapter()][0]
      el('[data-a="bookmark"]').classList.toggle(
        'on',
        doc.marks.some((m) => m.at === at),
      )
      delayedSave()
    }
    const final = sheet.scrollHeight - lastY - sheet.clientHeight <= 1
    sheet.classList.toggle('more-below', !final)
    end = final ? body.length : Math.max(at + 1, visibleOffset(y + sheet.clientHeight))
  }
  update()
  sheet.onscroll = update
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
  // A chapter boundary is a heading, not a mandatory page break.
  let limit = reverse ? Math.max(0, from - 12000) : Math.min(body.length, from + 12000)
  if (!reverse) {
    while (limit < body.length && joined.test(body[limit])) limit++
  }
  let low = 1,
    high = Math.abs(limit - from)
  while (low < high) {
    const length = Math.ceil((low + high) / 2)
    typeset(paper, reverse ? from - length : from, reverse ? from : from + length)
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
  // Keep the title with the first line of its chapter when possible.
  if (next < body.length) {
    const header = doc.chapters[chapter(next - 1)]
    if (
      header[1] > from &&
      body.slice(from, header[1]).trim() &&
      !body.slice(header[1], next).trim().includes('\n')
    )
      next = header[1]
  }
  typeset(paper, from, next)
  paper.scrollTop = 0
  next = skipSpace(body, next)
  return Math.min(body.length, next)
}
let fitFrame = 0,
  pageOrigin = 0
function scheduleFit() {
  cancelAnimationFrame(fitFrame)
  fitFrame = requestAnimationFrame(() => {
    if (mode === 'reader') fit()
  })
}
function fit() {
  const sheet = el('.sheet')
  if (!sheet) return
  if (doc.graphic) {
    el('.leaves').style.setProperty('--size', graphicZoom * 100 + '%')
    return
  }
  applyTypography(sheet)
  if (pref.flow) return continuous(sheet)
  if (sheet.classList.contains('pair') !== (pref.spread && wideEnough())) return reader()
  const papers = sheet.querySelectorAll('article')
  const body = doc.body
  function layout(start) {
    let cursor = start
    for (const paper of papers) {
      if (cursor >= body.length) paper.replaceChildren()
      else cursor = measure(paper, cursor)
    }
    pageOrigin = start
    end = cursor
  }
  let origin = at
  // Seeking to the last word or restoring a finished book should reveal
  // the last complete screen, never a page containing only punctuation.
  if (!historyPages.length && at > 0 && at !== end) {
    const last = body.trimEnd().length
    if (at >= last - 1 || (!body.slice(at, at + 512).includes(' ') && last - at < 65)) {
      let start = last
      for (const paper of papers) {
        if (!start) break
        start = measure(paper, start, true)
      }
      layout(start)
      if (end > at) return
    }
    if (!/\s/u.test(body[at - 1]) || joined.test(body[at])) {
      const start = wordStart(body, at, Math.max(0, at - 96))
      if (at - start < 96) origin = start
    }
  }
  layout(origin)
  if (end <= at && origin !== at) layout(at)
}
async function go(n) {
  stop()
  if (doc.graphic) {
    const page = Math.min(Math.max(0, n), doc.pages - 1)
    doc = await call('page', { id: book.id, page: page + 1, spread: pref.spread })
    if (doc.warning) notice(doc.warning)
    at = doc.at
  } else {
    movePosition(n)
    end = 0
  }
  render()
  delayedSave()
}
function scrollText(direction, byLine = false) {
  const sheet = el('.sheet.flow')
  const line = (pref.leading * pref.zoom) / 100
  const distance = byLine ? line : Math.max(line, sheet.clientHeight - line)
  sheet.scrollBy(0, Math.round(direction * distance))
  sheet.onscroll()
}
async function turn(direction) {
  if (!doc.graphic && pref.flow) return scrollText(direction)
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
  if (!pageOrigin) return
  let prev = pageOrigin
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
 <div class="row"><span class="cap">Скорочтение</span>${button('chapter', 'Главы', 'menu') + button('bookmark', '', 'badge', '', 'Закладка') + (window.readerTools?.buttons?.() || '') + focusButtons()}</div></div>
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
function markerEnd(text, start) {
  if (start && !/\n[ \t]*$/u.test(text.slice(Math.max(start - 80, 0), start))) return start
  if (dialoguePause.test(text.slice(start, start + 64)) && doc.roleIndex?.get(start) !== 'list') return start
  const marker = text.slice(start, start + 40).match(/^(?:[-*+•‣▪◦]|\d{1,6}[.)]|#{1,6})[ \t]+(?=\S)/u)
  return start + (marker?.[0].length || 0)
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
  if (markerEnd(text, m.index) > m.index) m = re.exec(text)
  at = m.index
  end = window.readerTools?.wordEnd?.(text, at, re.lastIndex) ?? re.lastIndex
  const v = Array.from(text.slice(at, end).replace(/\s+/gu, ' ')),
    mid = end > re.lastIndex ? Math.floor(v.length / 2) : Math.min(6, Math.floor(v.length / 3))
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
    const prev = window.readerTools?.previousWord?.(doc.body, at) ?? wordStart(doc.body, i, 0)
    movePosition(markerEnd(doc.body, prev) >= at && prev ? wordStart(doc.body, prev, 0) : prev)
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
    window.readerTools?.pauseReading?.()
    stop()
    delayedSave()
    return
  }
  window.readerTools?.resumeReading?.()
  el('#run').innerHTML = icon('pause') + 'Пауза'
  const advance = () => {
    const factor = /[.!?…]$/.test(doc.body[end - 1]) ? 1.7 : /[,:;]$/.test(doc.body[end - 1]) ? 1.3 : 1
    wordTimer = setTimeout(
      () => {
        if (step(1)) advance()
      },
      window.readerTools?.wordDelay?.(doc.body, at, end, pref.wpm) ?? (60000 * factor) / pref.wpm,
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
  leaveMode()
  audio.pause()
  sound = data
  useProfile(null, null)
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
  if (!t || t.available === false) return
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
      if (player !== audio || mode !== 'audio') return
      const next = window.readerTools?.adjacent?.(1) ?? sound.index + 1
      if (sound.tracks[next]) {
        sound.index = next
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
 <div class="row">${button('sounds', '<span>Файлы</span>', 'plus', 'outline', 'Добавить файлы') + button('audioFolder', '<span>Папка</span>', 'folder', '', 'Добавить папку') + button('scanAudio', '', 'recent', 'outline', 'Обновить папки · F5') + button('queue', '<span>Дорожки</span>', 'menu', '', 'Дорожки') + (window.readerTools?.buttons?.() || '') + focusButtons()}</div></div>
 ${
   t
     ? `<div class="listenPane"><div class="cover"><div class="fallback" style="--h:163">${icon('phones')}<strong>Аудиокнига</strong></div></div>
 <div class="set"><div class="cap accent">Дорожка ${sound.index + 1} из ${sound.tracks.length}</div><h1>${esc(t.name)}</h1>
 <div class="soft tagline">${t.available === false ? 'Дорожка недоступна. Подключите носитель и нажмите F5.' : 'Сохранение позиции · автоматически'}</div>
 <input type="range" min="0" max="1" step=".1" value="0" id="seekAudio" aria-label="Позиция воспроизведения">
 <div class="spread"><b id="elapsed"></b><small id="length"></small></div>
 <div class="row controls">${button('track:-1', '', 'back', 'outline', 'Предыдущая дорожка') + button('seek:-15', '−15 с', '', 'outline') + button('listen', 'Слушать', 'play', 'leader') + button('seek:15', '+15 с', '', 'outline') + button('track:1', '', 'next', 'outline', 'Следующая дорожка')}</div>
 <div class="row controls">${button('rate:-10', '−', '', 'outline', 'Медленнее')}<span id="rate" class="counter"></span>${button('rate:10', '+', '', 'outline', 'Быстрее') + button('flag', '', 'badge', 'outline', 'Поставить закладку') + button('flags', 'Метки')}</div>
 </div></div>`
     : `<div class="welcome"><h2>Слушайте с того места, где остановились</h2><p>Добавьте дорожки или целую папку. Для поиска новых файлов нажмите F5.</p>${button('audioFolder', 'Выбрать папку', 'folder', 'on')}</div>`
 }
 <div class="spread afoot"><div class="row">${icon('phones')}<span id="soundStatus" role="status"></span></div><small>Пробел · пауза &nbsp; ← → · 15 секунд</small></div></div>${recover()}`
  if (t) {
    if (t.available === false) {
      el('#seekAudio').disabled = true
      root.querySelectorAll('[data-a="listen"], [data-a="flag"], [data-a^="seek:"]').forEach((b) => {
        b.disabled = true
      })
    }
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
        .map(
          (m) =>
            button(
              'go:' + m.at,
              esc(m.note || m.title || m.excerpt || 'Закладка'),
              'badge',
              m.at === at ? 'on' : '',
            ) +
            (m.range ? button('tool:edit-' + doc.marks.indexOf(m), 'Изменить цитату', '', 'outline') : ''),
        )
        .join(''),
  )
  el('#note').value = doc.marks.find((m) => m.at === at && m.own)?.note || ''
}
async function act(action) {
  const [a, arg] = action.split(':'),
    n = Number(arg)
  const paletteScroll = modal.open ? el('dialog .stack').scrollTop : 0
  if (modal.open && !['settings', 'reading', 'resetType', 'skin', 'palette', 'appearance', 'fx', 'applyColors'].includes(a)) modal.close()
  if (a === 'tool') return window.readerTools?.act?.(action.slice(5))
  if (mode === 'audio' && current()?.available === false && ['listen', 'seek', 'flag', 'time'].includes(a))
    return notice('Дорожка недоступна. Подключите носитель и нажмите F5.')
  switch (a) {
    case 'quit':
      return post('exit')
    case 'close':
      return
    case 'releases':
      return post('releases')
    case 'rail':
      if (compactRail.matches) expandedSmall = !expandedSmall
      else pref.rail = !pref.rail
      theme()
      return updateRail()
    case 'help':
      return settings('help')
    case 'settings':
      return settings(arg)
    case 'prefs':
      return settings()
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
      preferences()
      if (a === 'palette' && n === palettes.length) el('#paint').scrollIntoView({ block: 'center' })
      else el('dialog .stack').scrollTop = paletteScroll
      el(`dialog [data-a="${action}"]`)?.focus({ preventScroll: true })
      return
    case 'group':
      if (n === 3 || n === 4 || n === 6) {
        const list = facets(n)
        return dialog(
          groups[n],
          list
            .map((k, i) => button((n === 3 ? 'author:' : n === 6 ? 'series:' : 'collection:') + i, esc(k)))
            .join('') || '<p>В библиотеке ещё нет данных</p>',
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
    case 'series':
      group = a === 'author' ? 3 : a === 'series' ? 6 : 4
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
      leaveMode()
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
      armPanels()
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
    case 'reading':
      pref.flow = n === 0
      pref.spread = n === 2
      historyPages = []
      theme()
      if (mode === 'reader') {
        end = 0
        reader()
      }
      typography()
      el('dialog [data-a="reading:' + n + '"]')?.focus()
      return
    case 'flow':
    case 'spread': {
      notice('')
      const wasSpread = pref.spread
      if (doc.graphic) pref.spread = !wasSpread
      else {
        const view =
          a === 'flow' ? (pref.flow ? 1 : 0) : pref.flow || !wasSpread ? 2 : 1
        pref.flow = view === 0
        pref.spread = view === 2
      }
      historyPages = []
      try {
        if (doc.graphic) await go(at)
        else {
          end = 0
          render()
          if (pref.spread && !wideEnough()) spreadHint()
        }
      } catch (error) {
        pref.spread = wasSpread
        theme()
        throw error
      }
      return
    }
    case 'resetType':
      Object.assign(pref, typeDefaults)
      historyPages = []
      theme()
      if (mode === 'reader') fit()
      return typography()
    case 'font':
      if (!doc.graphic) return typography()
      return dialog(
        'Масштаб страниц',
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
      el('[data-a="bookmark"]')?.classList.toggle(
        'on',
        doc.marks.some((m) => m.at === at),
      )
      return notice(existing ? 'Закладка снята' : 'Закладка добавлена')
    }
    case 'remove':
      await saveBook(true)
      el('[data-a="bookmark"]')?.classList.toggle(
        'on',
        doc.marks.some((m) => m.at === at),
      )
      return
    case 'note': {
      const note = el('#note').value.trim()
      if (!note) return notice('Введите текст заметки')
      await saveBook(true, note)
      el('[data-a="bookmark"]')?.classList.add('on')
      return notice('Заметка сохранена')
    }
    case 'prev':
    case 'next':
      return turn(a === 'next' ? 1 : -1)
    case 'speed':
      leaveMode()
      historyPages = []
      if (mode === 'speed') slim = false
      end = 0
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
      return window.readerTools.queue()
    case 'track':
    case 'file': {
      const i = a === 'track' ? (window.readerTools?.adjacent?.(n) ?? sound.index + n) : n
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
  if (k === 'escape' && !modal.open && !el('#progress').hidden && !el('#cancelImport').hidden) {
    e.preventDefault()
    return el('#cancelImport').click()
  }
  if (modal.open) {
    if (k === 'enter' && e.target.id === 'note') {
      e.preventDefault()
      dispatch('note')
    }
    return
  }
  if ((e.metaKey || e.ctrlKey) && (e.code === 'Comma' || k === ',')) {
    e.preventDefault()
    return dispatch('prefs')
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
  else if (mode === 'reader' && !doc.graphic && pref.flow && ['arrowup', 'arrowdown'].includes(k)) {
    e.preventDefault()
    return scrollText(k === 'arrowup' ? -1 : 1, true)
  } else if (mode === 'reader')
    a = {
      v: doc.graphic ? '' : 'flow',
      a: 'font',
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
    if (!pref.swipe && Math.abs(dx) > Math.abs(dy)) return
    const delta = Math.abs(dx) > Math.abs(dy) ? dx : dy
    if (mode === 'reader' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault()
      if (!pinching && dy && (pref.pinch || !e.ctrlKey)) zoom(-Math.sign(dy))
      return
    }
    if (mode === 'reader' && doc.graphic && graphicZoom > 1) return
    if (mode === 'reader' && !doc.graphic && pref.flow && Math.abs(dx) <= Math.abs(dy)) {
      // Keep native inertia, wheel acceleration and high-resolution trackpad scrolling.
      if (!e.target.closest?.('.sheet.flow') && dy) {
        e.preventDefault()
        const sheet = el('.sheet.flow')
        sheet.scrollBy(
          0,
          dy *
            (e.deltaMode === 1
              ? (pref.zoom * pref.leading) / 100
              : e.deltaMode === 2
                ? sheet.clientHeight
                : 1),
        )
      }
      return
    }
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
    // A mouse often reports several identical pixel-sized notches. Treat each
    // one as a turn, but lock small inertial events from a single finger swipe.
    const notch = e.deltaMode !== 0 || (!dx && [96, 100, 120].includes(Math.abs(dy)))
    if (now - wheelAt > 165 || Math.sign(wheelSum) !== Math.sign(delta) || notch) {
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
      if (!pref.pinch) return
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
    scheduleFit()
    historyPages = []
  }
})
compactRail.addEventListener('change', () => {
  expandedSmall = false
  if (mode === 'library') updateRail()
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
  leaveMode()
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
    const data = await call('library')
    group = [0, 1, 5, 0][pref.start]
    await accept(data)
    if (pref.start === 3 && !data.auto && !data.notice && mode === 'library' && last()) await open(last().id)
  } catch (e) {
    library()
    report(e)
  }
  post('ready')
}
init()
