// Only injected into an isolated debug run with synthetic books.
;(async () => {
  const wait = (t) => new Promise((r) => setTimeout(r, t))
  const assert = (cond, message) => {
    if (!cond) throw Error(message)
  }
  try {
    for (let i = 0; i < 100 && !books.length; i++) await wait(100)
    assert(books.length, 'empty library')
    if (mode === 'audio') {
      audio.muted = true
      await audio.play()
      // The hidden WebView can delay the first clock tick while opening books.
      for (let i=0; i<50 && audio.currentTime===0 && !audio.error; i++) await wait(100)
      assert(audio.currentTime > 0, 'sound · ready=' + audio.readyState + ' paused=' + audio.paused + ' code=' + audio.error?.code)
      audio.pause()
      await saveTrack(true)
      await act('tool:menu')
      assert(el('[data-a="tool:timer-15"]'), 'audio timer')
      await act('tool:timer-15')
      await act('tool:menu')
      assert(el('[data-a="tool:timer-0"]'), 'cancel timer')
      await act('tool:timer-0')
      await act('tool:scope-all')
      assert(sound.allTracks, 'entire queue')
      await act('tool:scope-folder')
      assert(!sound.allTracks, 'folder queue')
      await act('queue')
      assert(el('dialog details[open] [data-a^="file:"]'), 'folder groups')
      await act('close')
      await act('back')
    }
    {
      const page = document.documentElement
      const desk = el('#desk')
      const previous = page.classList.contains('book-inactive')
      desk.style.minHeight = '300vh'
      window.setBookFocus(true)
      scrollTo(0, 120)
      const width = desk.offsetWidth
      const top = scrollY
      window.dispatchEvent(new Event('blur'))
      assert(page.matches('.book-inactive:has(#desk)'), 'inactive library')
      assert(desk.offsetWidth === width && scrollY === top, 'stable library gutter')
      window.dispatchEvent(new Event('focus'))
      assert(!page.classList.contains('book-inactive') && scrollY === top, 'active library')
      desk.style.minHeight = ''
      scrollTo(0, 0)
      window.setBookFocus(!previous)
    }
    const b = books.find((b) => b.fmt === 'fb2') || books[0]
    assert(el('#sort') && el('#filter') && !el('[data-a="drawer"]'), 'single filter and sort')
    await act('prefs')
    assert(el('dialog [data-a="settings:reading"]'), 'settings')
    await act('settings:speed')
    assert(el('#opt-warmup') && el('#opt-difficult') && el('#opt-rewind'), 'advanced reading')
    assert(el('#rs-demo b') && el('[data-speed="guide_width_dp"]'), 'live preview')
    const guideSize = el('#opt-guide_width_dp')
    guideSize.value = 3
    guideSize.dispatchEvent(new Event('input', { bubbles:true }))
    assert(el('#rs-demo .rs-guide').style.getPropertyValue('--rs-stroke') === '3px', 'guide width')
    guideSize.dispatchEvent(new Event('change', {bubbles:true}))
    await speedTools.load()
    assert((await call('speedGet')).guide_width_dp === 3, 'shared speed settings')
    await act('close')
    {
      const state = pref.rail
      await act('rail')
      assert(pref.rail !== state, 'sidebar')
      await act('rail')
    }
    if (b.directory) {
      await act('group:5')
      assert(el('[data-a^="dir:"]'), 'folder navigation')
      await act('dir:0')
      assert(directory, 'directory')
      await act('up')
      assert(!directory, 'parent')
      await act('group:0')
    }
    showProgress({ stage: 'Проверка', done: 1, total: 4 })
    assert(el('#progress b').textContent.startsWith('25%'), 'progress')
    assert(el('#cancelImport').hidden, 'initial progress')
    showProgress({ stage: 'Проверка', done: 1, total: 4, token: 42 })
    assert(!el('#cancelImport').hidden, 'cancellable progress')
    hideProgress()
    await open(b.id)
    assert(doc.body && end > at, 'page layout')
    assert(el('[data-a="tool:menu"]'), 'reader tools')
    await act('tool:menu')
    await act('tool:card')
    el('#opt-series').value = 'Истории'
    el('#opt-folder').value = 'На выходные'
    await act('tool:save-card')
    assert(book.series === 'Истории' && book.folders.includes('На выходные'), 'edit card')
    const node = el('article [data-at]').firstChild
    const range = document.createRange()
    range.selectNodeContents(node)
    const picked = range.toString()
    getSelection().removeAllRanges()
    getSelection().addRange(range)
    await wait(100)
    assert(el('.save-quote [data-a^="speed:"]'), 'speed from selection')
    await act('tool:quote')
    el('#quoteText').value = 'Пример цитаты'
    el('#opt-autoTint').checked = false
    el('#quoteTint').value = '#ff9922'
    await act('tool:quote-save')
    assert(
      doc.marks.some((m) => m.range && m.excerpt === picked && m.color === 0xff9922),
      'selected passage',
    )
    const savedFlow = pref.flow
    await act('font')
    assert(el('#bookProfile') && el('dialog [data-field="leading"]'), 'reading preferences for this book')
    await act('close')
    if (!savedFlow) await act('flow')
    const stream = el('.sheet.flow')
    assert(stream && stream.querySelector('article [data-at]'), 'continuous mode')
    if (stream.scrollHeight > stream.clientHeight + 220) {
      const firstOffset = at
      stream.scrollTop += 200
      stream.onscroll()
      assert(at > firstOffset, 'scroll updates position')
      const position = at
      await act('font')
      const slider = el('dialog [data-field="leading"]')
      const value = slider.value
      for (const leading of [175, value]) {
        slider.value = leading
        slider.dispatchEvent(new Event('input', { bubbles: true }))
        await wait(60)
        assert(at === position, 'preserve position after reflow')
      }
      await act('close')
      await go(firstOffset)
    }
    await act('flow')
    if (pref.spread) await act('spread')
    const first = end
    await act('spread')
    assert(document.querySelectorAll('article').length === 2 && end > at, 'text spread')
    await act('spread')
    assert(end === first, 'return to one page')
    if (end < doc.body.length) {
      const start = at
      el('article').dispatchEvent(new WheelEvent('wheel', { deltaY: 96, bubbles: true, cancelable: true }))
      await wait(50)
      assert(at === first, 'wheel')
      await act('prev')
      assert(at === start, 'restore after wheel')
    }
    await act('search')
    const q = el('#find')
    q.value = doc.body.slice(0, 12)
    q.oninput()
    assert(el('.found [data-a="go:0"]'), 'literal search')
    q.value = '[.*('
    q.oninput()
    assert(!el('.found button'), 'search syntax')
    await act('close')
    await go(24)
    await saveBook(true, 'Тест 📖')
    await act('speed')
    await act('tool:menu')
    el('#opt-mode').value = 'phrase'
    el('#opt-pacing_mode').value = 'constant'
    el('#opt-adaptive_chunk_size').checked = false
    el('#opt-warmup').checked = false
    el('#opt-chapter_intro_ms').value = 0
    el('#opt-words').value = 3
    await act('tool:speed-save')
    const tools = speedTools
    const sample = 'День один. День два три\nРаздел'
    assert(tools.wordEnd(sample, 0, 4) === 10, 'sentence break')
    assert(tools.previousWord(sample, 24) === 11, 'previous group')
    assert(tools.wordDelay(sample, 11, 23, 300) === 600, 'phrase duration')
    await act('tool:menu')
    assert(el('#opt-guide_width_dp').value === '3', 'guide setting survives reopening')
    el('#opt-mode').value = 'rsvp'
    el('#opt-words').value = 1
    el('#opt-progress_mode').value = 'both'
    el('#opt-image_pause_ms').value = 500
    await act('tool:speed-save')
    assert(!el('#rs-chapter').hidden && el('#rs-preview .rs-here'), 'chapter progress and pause text')
    const startSpeed = at
    await act('step:1')
    assert(at > startSpeed, 'step forward')
    await act('step:-1')
    assert(at === startSpeed, 'back to same word')
    run()
    for (let i = 0; i < 30 && at <= 24; i++) await wait(100)
    stop()
    const pos = at
    assert(pos > 24, 'speed')
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await wait(50)
    assert(mode === 'reader' && at === pos, 'escape from speed')
    await act('back')
    await open(b.id)
    assert(at === pos && doc.marks.some((m) => m.at === 24 && m.note === 'Тест 📖'), 'progress and marks')
    if (savedFlow) await act('flow')
    await act('back')
    await act('group:6')
    assert(el('dialog [data-a^="series:"]'), 'series')
    await act('close')
    await act('layout:1')
    assert(
      el('.shelf.list') && getComputedStyle(el('.shelf.list')).gridTemplateColumns.split(' ').length === 1,
      'list layout',
    )
    await act('layout:2')
    assert(el('.shelf.plain') && !el('.cover'), 'compact list without covers')
    await act('layout:0')
    // Optional real EPUB with punctuation and a raster, generated by test-formats.py.
    const fixture = books.find((b) => b.fmt === 'epub' && b.title === 'Стихи')
    if (fixture) {
      await open(fixture.id)
      if (!pref.flow) await act('flow')
      await go(0)
      const rows = [...document.querySelectorAll('article [data-at]')]
      for (const pause of ['…', '...', '- ...Тише', '— …Можно?']) {
        assert(rows.some((p) => p.localName === 'p' && p.textContent === pause), 'ellipsis ' + pause)
      }
      assert(el('article li') && el('[data-role=quote]') && el('[data-role=code]'), 'EPUB semantics')
      const picture = el('.book-pictures img')
      assert(picture, 'inline illustration')
      await picture.decode()
      await act('tool:image-0')
      await el('dialog .large-picture').decode()
      await act('close')
      await act('back')
    }
    for (const g of books.filter((b) => ['pdf', 'cbz', 'cbr'].includes(b.fmt))) {
      await open(g.id)
      await el('.page').decode()
      assert(doc.pages, 'page image')
      if (g.title === 'Text' && g.fmt === 'pdf') {
        await go(1)
        await act('tool:pdf')
        assert(doc.body.includes('Second page') && chapter() === 1, 'read text of second PDF page')
        await act('tool:pdf')
        assert(doc.graphic && at === 1, 'return to original PDF page')
        await go(0)
      }
      await act('spread')
      if (doc.pages > at + 1) {
        assert(document.querySelectorAll('.page').length === 2, 'image spread')
        await el('.page:last-child').decode()
      }
      await act('spread')
      await act('back')
    }
    if (window.testReader && fixture) {
      await open(fixture.id)
      await act('tool:menu')
      assert(el('.bar [data-a="tool:roles"]'), 'dialogue shortcut')
      assert(el('dialog [data-a="tool:native"]'), 'native reader action')
      assert(el('dialog [data-a="tool:roles"]'), 'native dialogue action')
      await act(window.testRoles ? 'tool:roles' : 'tool:native')
      assert(mode === 'library', 'yield to native reader')
      for (let i = 0; i < 80; i++) {
        const updated = await call('library')
        if (updated.books.find((row) => row.id === fixture.id)?.marks) break
        await wait(100)
      }
      await open(fixture.id)
      assert(doc.marks.some((m) => m.own), 'native bookmark in desktop reader')
      await act('back')
    }
    post('smoke', {
      status: 'ok · ' + books.length + ' books · ' + sound.tracks.length + ' tracks · ' + pos,
    })
  } catch (e) {
    post('smoke', {
      status: 'fail · ' + e.message + ' · ' + e.stack + ' · ' + el('#notice').textContent,
    })
  }
})()
