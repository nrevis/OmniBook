// Optional reader commands live here so the reading surface stays uncluttered.
;(() => {
  const stateKey = 'omni-book-reading-tools'
  const options = {
    rate: 1,
    voice: '',
    chapterStop: false,
  }
  try {
    const saved = JSON.parse(localStorage.getItem(stateKey) || '{}')
    if (typeof saved.voice === 'string') options.voice = saved.voice
    if (Number.isFinite(saved.rate) && saved.rate >= 0.5 && saved.rate <= 2) options.rate = saved.rate
    if (typeof saved.chapterStop === 'boolean') options.chapterStop = saved.chapterStop
  } catch {}
  function storeOptions() {
    try {
      localStorage.setItem(stateKey, JSON.stringify({...JSON.parse(localStorage.getItem(stateKey) || '{}'), ...options}))
    } catch {
      notice('Настройки действуют до закрытия окна')
    }
  }
  icons.tools =
    'M5 10a2 2 0 1 1 0 4 2 2 0 0 1 0-4M12 10a2 2 0 1 1 0 4 2 2 0 0 1 0-4M19 10a2 2 0 1 1 0 4 2 2 0 0 1 0-4'
  const cmd = (key, label, glyph = '', active = false) =>
    button('tool:' + key, label, glyph, active ? 'on' : '')
  const check = (key, label, active) =>
    '<label class="toolcheck"><input type="checkbox" id="opt-' +
    key +
    '" ' +
    (active ? 'checked' : '') +
    '>' +
    label +
    '</label>'
  const field = (name, label, value = '') =>
    '<label class="toolfield">' +
    label +
    '<input autocomplete="off" id="opt-' +
    name +
    '" maxlength="300" value="' +
    esc(value) +
    '"></label>'
  const selectTool = (name, label, choices, value) =>
    '<label class="toolfield">' +
    label +
    '<select id="opt-' +
    name +
    '">' +
    choices
      .map(
        ([v, s]) =>
          '<option value="' + esc(v) + '" ' + (v === value ? 'selected' : '') + '>' + esc(s) + '</option>',
      )
      .join('') +
    '</select></label>'
  const get = (name) => el('#opt-' + name)
  const panels = (content) => '<section class="toolset">' + content + '</section>'
  function adjacent(direction) {
    const { index, tracks, order, allTracks } = sound
    if (!tracks[index] || Math.abs(direction) !== 1) return -1
    const list = allTracks || !order ? tracks.map((_, i) => i) : order
    for (let j = list.indexOf(index) + direction; j >= 0 && j < list.length; j += direction) {
      const t = tracks[list[j]]
      if (t.available !== false && (allTracks || t.folder === tracks[index].folder)) return list[j]
    }
    return -1
  }
  let timer = 0,
    deadline = 0
  function clearSleep() {
    clearTimeout(timer)
    timer = 0
    deadline = 0
  }
  function sleep(minutes) {
    clearSleep()
    if (minutes) {
      deadline = Date.now() + minutes * 60000
      timer = setTimeout(expire, minutes * 60000)
    }
    notice(minutes ? 'Таймер сна · ' + minutes + ' мин' : 'Таймер сна отключён')
  }
  function expire() {
    if (!deadline || deadline > Date.now()) return
    clearSleep()
    if (mode === 'audio') {
      audio.pause()
      saveTrack().catch(report)
    }
    stopVoice()
    notice('Воспроизведение остановлено по таймеру')
  }
  document.addEventListener('visibilitychange', expire)
  const timerMenu = () =>
    '<div class="cap">Таймер сна' +
    (deadline ? ' · осталось ' + Math.ceil((deadline - Date.now()) / 60000) + ' мин' : '') +
    '</div><div class="row sleepy">' +
    [15, 30, 45, 60].map((n) => cmd('timer-' + n, n + ' мин')).join('') +
    (deadline ? cmd('timer-0', 'Выключить') : '') +
    '</div>'
  function queue() {
    if (!sound.tracks.length) return dialog('Дорожки', button('sounds', 'Добавить файлы', 'plus'))
    const rows = new Map()
    const order = sound.order || sound.tracks.map((_, i) => i)
    for (const i of order) {
      const t = sound.tracks[i]
      if (!rows.has(t.folder)) rows.set(t.folder, [])
      rows.get(t.folder).push(i)
    }
    const parts = [...rows.entries()].map(
      ([folder, indices]) =>
        '<details class="tracklist" ' +
        (indices.includes(sound.index) ? 'open' : '') +
        '><summary title="' +
        esc(folder) +
        '">' +
        esc(basename(cleanPath(folder))) +
        ' · ' +
        indices.length +
        (indices.some((i) => sound.tracks[i].available === false)
          ? ' · недоступно ' + indices.filter((i) => sound.tracks[i].available === false).length
          : '') +
        '</summary>' +
        indices
          .map((i) => {
            const t = sound.tracks[i]
            return button(
              'file:' + i,
              esc(t.name) + (t.available === false ? ' · Недоступно' : ''),
              'phones',
              i === sound.index ? 'on' : '',
            )
          })
          .join('') +
        '</details>',
    )
    dialog(
      'Дорожки',
      (sound.folders.length ? cmd('sources', 'Подключённые папки', 'folder') : '') + parts.join(''),
    )
    el('dialog .tracklist .on')?.scrollIntoView({ block: 'nearest' })
  }
  function sources() {
    dialog(
      'Папки аудиокниг',
      panels(
        '<div class="soft">Если отключить обновление папки, уже добавленные дорожки, их позиции и файлы сохранятся.</div>' +
          sound.folders
            .map((path, i) => '<strong>' + esc(path) + '</strong>' + cmd('forget-' + i, 'Не обновлять'))
            .join('') +
          button('audioFolder', 'Подключить папку', 'plus'),
      ),
    )
  }
  let quote = null
  let bubble = null
  function rangePosition(node, offset) {
    const block = (node.nodeType === 1 ? node : node.parentElement)?.closest('.sheet [data-at]')
    if (!block?.source) return null
    const prefix = document.createRange()
    prefix.selectNodeContents(block)
    prefix.setEnd(node, offset)
    let pos = block.source.offset + prefix.toString().length
    for (const [gap, length] of block.source.gaps) if (gap <= pos) pos += length
    return Math.min(block.source.stop, pos)
  }
  function hideBubble() {
    bubble?.remove()
    bubble = null
  }
  document.addEventListener('selectionchange', () => {
    hideBubble()
    const sel = getSelection()
    if (modal.open || mode !== 'reader' || !doc?.body || !sel.rangeCount || sel.isCollapsed) return
    const r = sel.getRangeAt(0)
    const start = rangePosition(r.startContainer, r.startOffset)
    const stop = rangePosition(r.endContainer, r.endOffset)
    if (start == null || stop == null || start >= stop || stop - start > 8000) return
    quote = { at: start, end: stop, id: book.id }
    const rect = r.getBoundingClientRect()
    bubble = document.createElement('div')
    bubble.className = 'row save-quote'
    bubble.innerHTML = cmd('quote', 'Сохранить цитату', '', true) +
      button('speed:' + start, 'Скорочтение', 'tempo', '', 'Начать с выделенного слова')
    bubble.addEventListener('pointerdown', (e) => e.preventDefault())
    el('main').append(bubble)
    const y = rect.top >= 56 ? rect.top - bubble.offsetHeight - 4 : rect.bottom + 4
    bubble.style.top = Math.max(4, Math.min(innerHeight - bubble.offsetHeight - 4, y)) + 'px'
    bubble.style.left = Math.max(4, Math.min(innerWidth - bubble.offsetWidth - 4, rect.left)) + 'px'
  })
  document.addEventListener('scroll', hideBubble, true)
  window.addEventListener('resize', hideBubble)
  function editQuote(mark) {
    if (mark) quote = { id: book.id, at: mark.at, end: mark.end }
    if (!quote || quote.id !== book.id) return
    hideBubble()
    const old = doc.marks.find((m) => m.range && m.at === quote.at && m.end === quote.end)
    quote.previous = old?.note
    quote.previousColor = old?.color ?? null
    const tint = '#' + (old?.color ?? 0xffd77d).toString(16).padStart(6, '0')
    const excerpt = doc.body.slice(quote.at, quote.end)
    dialog(
      'Цитата',
      panels(
        '<blockquote>' +
          esc(excerpt) +
          '</blockquote>' +
          '<label class="toolfield">Заметка<textarea id="quoteText" maxlength="4000" rows="3">' +
          esc(old?.note || '') +
          '</textarea></label>' +
          '<div class="quote-tint">' +
          check('autoTint', 'Цвет темы', old?.color == null) +
          '<label>Свой цвет <input id="quoteTint" type="color" value="' + tint + '"></label></div>' +
          cmd('quote-save', 'Сохранить', '', true) +
          (old ? cmd('quote-remove', 'Удалить цитату…') : ''),
      ),
    )
    el('#quoteTint').oninput = () => { get('autoTint').checked = false }
    el('#quoteText').focus()
  }
  async function saveQuote(remove) {
    if (!quote || quote.id !== book.id) return
    const target = doc,
      b = book
    const color = remove || get('autoTint').checked ? null : parseInt(el('#quoteTint').value.slice(1), 16)
    const marks = await call('annotation', { ...quote, color, remove, note: remove ? '' : el('#quoteText').value })
    target.marks = marks
    b.marks = marks.length
    quote = null
    if (doc === target) {
      getSelection().removeAllRanges()
      paintQuotes()
      notice(remove ? 'Цитата удалена' : 'Цитата в разделе «Метки»')
    }
  }
  // Highlights use DOM ranges, leaving the measured text and page breaks intact.
  let observer = null
  const quoteOverlays = new Set()
  let quoteStyle
  function paintQuotes() {
    if (!window.CSS?.highlights || !window.Highlight) return
    const list = (doc?.marks || []).filter((m) => m.range).sort((a, b) => a.at - b.at)
    for (const key of quoteOverlays) CSS.highlights.delete(key)
    quoteOverlays.clear()
    const colors = new Map()
    const rules = []
    const cues = doc?.dialogues || []
    const roles = new Map()
    for (const block of document.querySelectorAll('.sheet [data-at]')) {
      const src = block.source,
        node = block.firstChild
      if (!src || node?.nodeType !== Node.TEXT_NODE) continue
      const offset = (pos) => {
        let i = pos - src.offset
        for (const [gap, len] of src.gaps) if (gap < pos) i -= len
        return Math.max(0, Math.min(i, node.length))
      }
      // Each visible block performs one binary search, including during
      // backwards scrolling. The source indices are UTF-16 offsets from Rust.
      let lo = 0, hi = cues.length
      while (lo < hi) {
        const mid = (lo + hi) >>> 1
        if (cues[mid][1] <= src.offset) lo = mid + 1
        else hi = mid
      }
      for (let i = lo; i < cues.length && cues[i][0] < src.stop; i++) {
        const [start, end, slot] = cues[i]
        if (!roles.has(slot)) {
          const key = 'speaker-' + slot
          const overlay = new Highlight()
          overlay.priority = -1
          roles.set(slot, overlay)
          quoteOverlays.add(key)
          CSS.highlights.set(key, overlay)
        }
        const range = document.createRange()
        range.setStart(node, offset(start))
        range.setEnd(node, offset(end))
        roles.get(slot).add(range)
      }
      for (const m of list) {
        if (m.at >= src.stop) break
        if (m.end <= src.offset) continue
        const range = document.createRange()
        range.setStart(node, offset(m.at))
        range.setEnd(node, offset(m.end))
        const rgb = Number.isInteger(m.color) ? m.color & 0xffffff : null
        if (!colors.has(rgb)) {
          const key = rgb == null ? 'reader-quote' : 'reader-quote-' + rgb
          const overlay = new Highlight()
          colors.set(rgb, overlay)
          quoteOverlays.add(key)
          CSS.highlights.set(key, overlay)
          if (rgb != null) {
            const hex = '#' + rgb.toString(16).padStart(6, '0')
            rules.push('::highlight(' + key + '){background-color:color-mix(in srgb,' + hex + ' 42%,transparent)}')
          }
        }
        colors.get(rgb).add(range)
      }
    }
    if (!quoteStyle) quoteStyle = document.head.appendChild(document.createElement('style'))
    quoteStyle.textContent = rules.join('\n')
  }
  function ready() {
    observer?.disconnect()
    hideBubble()
    voiceLabel()
    paintQuotes()
    if (doc.body && window.CSS?.highlights) {
      observer = new MutationObserver(paintQuotes)
      observer.observe(el('.sheet'), { childList: true, subtree: true })
    }
  }
  function audioSettings() {
    const active = current()
    if (!active) return notice('Добавьте дорожки в библиотеку')
    const count = sound.tracks.filter((t) => t.folder === active.folder).length
    dialog(
      'Воспроизведение',
      panels(
        '<div class="cap">Порядок дорожек</div>' +
          cmd(
            'scope-folder',
            esc(basename(cleanPath(active.folder))) + ' · ' + count,
            'folder',
            !sound.allTracks,
          ) +
          cmd('scope-all', 'Вся очередь · ' + sound.tracks.length, 'menu', sound.allTracks) +
          '<div class="soft">В режиме папки воспроизведение остановится после последнего файла в ней.</div>' +
          timerMenu(),
      ),
    )
  }
  function card() {
    dialog(
      'Карточка книги',
      panels(
        field('title', 'Название', book.title) +
          field('author', 'Автор', book.author) +
          field('series', 'Серия', book.series) +
          field('number', 'Номер в серии', book.number) +
          (book.folders.length
            ? '<div class="soft">Коллекции · ' + esc(book.folders.join(', ')) + '</div>'
            : '') +
          field('folder', 'Добавить в коллекцию') +
          '<small class="soft">Изменения сохраняются только в библиотеке.</small>' +
          cmd('save-card', 'Сохранить', '', true),
      ),
    )
  }
  async function saveCard() {
    const data = Object.fromEntries(
      ['title', 'author', 'series', 'number', 'folder'].map((k) => [k, get(k).value]),
    )
    const target = book
    const changes = await call('metadata', { id: target.id, ...data })
    Object.assign(target, changes)
    searchable.delete(target)
    if (book === target) {
      title(book.title)
      const h = el('.bookline b.truncate')
      if (h) h.textContent = book.title
    }
    notice('Карточка сохранена')
  }
  function more() {
    if (mode === 'audio') return audioSettings()
    if (mode === 'speed') return speedTools.settings()
    const info = [book.fmt.toUpperCase(), pct() + '%', stamp(book.time || 0)].join(' · ')
    const refs = (doc.links || []).filter(([from]) => from >= at && from < end)
    dialog(
      'В книге',
      panels(
        '<div class="soft">' +
          esc(info) +
          '</div>' +
          (book.fmt === 'pdf'
            ? cmd('pdf', doc.graphic ? 'Читать текст PDF' : 'Вернуться к страницам PDF', 'layers')
            : '') +
          (doc.body ? cmd('voice', speaking ? 'Озвучка · читаю' : 'Читать вслух', 'phones') : '') +
          (doc.body && ['fb2', 'epub', 'txt', 'md', 'markdown'].includes(book.fmt)
            ? cmd('native', 'Читать в Rust', 'layers') + cmd('roles', 'Диалоги и голоса · Rust', 'phones')
            : '') +
          cmd('card', 'Карточка и коллекции', 'box') +
          (refs.length
            ? '<div class="cap">Сноски и ссылки</div>' +
              refs.map(([, label, pos]) => button('go:' + pos, esc(label || 'Перейти'))).join('')
            : ''),
      ),
    )
  }

  // Never send book passages to network voices, even when one is the system default.
  let speaking = false,
    speechId = 0,
    phrase = null
  const synth = window.speechSynthesis
  const localVoices = () => synth?.getVoices?.().filter((v) => v.localService === true) || []
  const voiceLabel = () => {
    const b = el('[data-a="tool:menu"]')
    if (!b || mode !== 'reader') return
    b.classList.toggle('on', speaking)
    b.title = speaking ? 'Остановить озвучку' : 'В книге'
    b.setAttribute('aria-label', b.title)
    b.innerHTML = icon(speaking ? 'pause' : 'tools')
  }
  function stopVoice() {
    speechId++
    if (speaking) synth?.cancel()
    speaking = false
    phrase = null
    voiceLabel()
  }
  function voices() {
    const list = localVoices()
    const pick =
      list.find((v) => v.voiceURI === options.voice) || list.find((v) => /^ru\b/i.test(v.lang)) || list[0]
    if (!pick || !window.SpeechSynthesisUtterance) {
      dialog(
        'Озвучка',
        panels(
          '<div class="soft">Локальные голоса недоступны. Проверьте установленные системные голоса. Для чтения используются только голоса на устройстве.</div>' +
            cmd('voice', 'Проверить ещё раз'),
        ),
      )
      return
    }
    dialog(
      'Озвучка',
      panels(
        selectTool(
          'voice',
          'Голос на устройстве',
          list.map((v) => [v.voiceURI, v.name + ' · ' + v.lang]),
          pick.voiceURI,
        ) +
          selectTool(
            'rate',
            'Скорость',
            [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].map((n) => [n, n + ' ×']),
            options.rate,
          ) +
          check('chapterStop', 'До конца главы', options.chapterStop) +
          cmd('speak', 'Читать с этого места', 'play', true) +
          timerMenu(),
      ),
    )
  }
  function speak() {
    const voice = localVoices().find((v) => v.voiceURI === get('voice').value)
    if (!voice) return notice('Голос больше недоступен')
    options.voice = voice.voiceURI
    options.rate = Number(get('rate').value)
    options.chapterStop = get('chapterStop').checked
    storeOptions()
    stopVoice()
    const id = speechId,
      source = doc
    const limit = options.chapterStop
      ? (doc.chapters[chapter() + 1]?.[1] ?? doc.body.length)
      : doc.body.length
    speaking = true
    voiceLabel()
    const read = async (position) => {
      if (id !== speechId || source !== doc || mode !== 'reader') return
      while (position < limit && /\s/u.test(source.body[position])) position++
      if (position >= limit) {
        stopVoice()
        return notice(limit === source.body.length ? 'Конец книги' : 'Конец главы')
      }
      const part = source.body.slice(position, Math.min(position + 400, limit))
      const cut = part.search(/(?:[.!?…](?=\s)|\n)/u)
      let n = cut >= 0 ? cut + 1 : part.length
      if (cut < 0 && position + n < limit && part.lastIndexOf(' ') > 0) n = part.lastIndexOf(' ')
      if (/[\uD800-\uDBFF]/.test(part[n - 1])) n--
      if (position >= end || position < at) await go(position)
      else {
        movePosition(position)
        delayedSave()
      }
      if (id !== speechId || source !== doc) return
      const u = new SpeechSynthesisUtterance(part.slice(0, n))
      phrase = u
      u.voice = voice
      u.lang = voice.lang
      u.rate = options.rate
      u.onend = () => {
        if (phrase === u && id === speechId)
          read(position + n).catch((e) => {
            stopVoice()
            report(e)
          })
      }
      u.onerror = () => {
        if (id === speechId) {
          stopVoice()
          notice('Системный голос не смог прочитать текст')
        }
      }
      synth.speak(u)
    }
    return read(at).catch((e) => {
      stopVoice()
      report(e)
    })
  }
  async function act(key) {
    if (/^image-\d+$/.test(key)) {
      const row = doc?.images?.[Number(key.slice(6))]
      if (!row?.[1].startsWith('data:image/png;base64,')) return
      dialog('Иллюстрация', '<img class="large-picture" alt="">')
      const img = el('dialog .large-picture')
      img.src = row[1]
      img.alt = row[2] || 'Иллюстрация'
      return
    }
    if (/^forget-\d+$/.test(key)) {
      const index = Number(key.slice(7))
      const packet = await call('forgetAudio', { index, folder: sound.folders[index] })
      sound.folders = packet.folders
      return sources()
    }
    if (/^edit-\d+$/.test(key)) return editQuote(doc.marks[Number(key.slice(5))])
    switch (key) {
      case 'sources':
        return sources()
      case 'quote':
        return editQuote()
      case 'quote-save':
        return saveQuote(false)
      case 'quote-remove':
        return dialog('Удалить цитату и заметку?', cmd('quote-delete', 'Удалить') + cmd('quote', 'Отмена'))
      case 'quote-delete':
        return saveQuote(true)
      case 'menu':
        return speaking ? stopVoice() : more()
      case 'roles':
      case 'native': {
        if (mode !== 'reader' || !doc?.body) return
        const currentBook = book
        leaveMode()
        await saveActive()
        if (book !== currentBook || mode !== 'reader') return
        await speedTools.load()
        await call('launchReader', { id: currentBook.id, roles: key === 'roles' })
        if (book !== currentBook || mode !== 'reader') return
        clearTimeout(saver)
        library()
        scrollTo(0, scroll)
        const refresh = () => {
          if (mode === 'library' && !modal.open)
            call('library').then((data) => {
              if (mode === 'library' && !modal.open) return accept(data)
            }).catch(report)
        }
        window.addEventListener('focus', refresh, { once: true })
        return
      }
      case 'voice':
        return voices()
      case 'speak':
        return speak()
      case 'card':
        return card()
      case 'save-card':
        return saveCard()
      case 'scope-folder':
      case 'scope-all': {
        const allTracks = key === 'scope-all'
        await saveTrack()
        const t = current()
        if (!t) return
        await call('listen', {
          index: sound.index,
          time: t.time || 0,
          src: t.src,
          rate: sound.rate,
          allTracks,
        })
        sound.allTracks = allTracks
        return notice(allTracks ? 'Вся очередь' : 'Только текущая папка')
      }
      case 'speed-save':
        return speedTools.save()
      case 'pdf': {
        if (book.fmt !== 'pdf') return
        stopVoice()
        await saveBook()
        const id = book.id
        const packet = doc.graphic
          ? await call('pdfText', { id })
          : await call('page', { id, page: chapter() + 1, spread: pref.spread })
        if (mode === 'reader' && book.id === id) {
          replaceDocument(packet)
          await saveBook()
        }
        return
      }
    }
    if (/^timer-(0|15|30|45|60)$/.test(key)) sleep(Number(key.slice(6)))
  }
  for (const event of ['pointerdown', 'wheel', 'keydown']) {
    document.addEventListener(
      event,
      (e) => {
        if (speaking && !e.target.closest?.('[data-a="tool:menu"]')) stopVoice()
      },
      { capture: true, passive: true },
    )
  }
  function buttons() {
    const label =
      mode === 'audio' ? 'Порядок и таймер сна' : mode === 'speed' ? 'Настроить скорочтение' : 'В книге'
    return button('tool:menu', '', 'tools', 'outline', label)
  }
  window.readerTools = {
    buttons,
    act,
    queue,
    adjacent,
    leaving() {
      speedTools.leave()
      observer?.disconnect()
      for (const key of quoteOverlays) CSS.highlights.delete(key)
      quoteOverlays.clear()
      hideBubble()
      quote = null
      clearSleep()
      stopVoice()
    },
    ready,
  }
})()
