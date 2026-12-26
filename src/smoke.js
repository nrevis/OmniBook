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
      await wait(400)
      assert(audio.currentTime > 0, 'sound')
      audio.pause()
      await saveTrack(true)
      await act('back')
    }
    const b = books.find((b) => b.fmt === 'fb2') || books[0]
    assert(el('#sort') && el('#filter') && !el('[data-a="drawer"]'), 'single filter and sort')
    if (!narrow.matches) {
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
    hideProgress()
    await open(b.id)
    assert(doc.body && end > at, 'page layout')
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
    run()
    await wait(500)
    stop()
    const pos = at
    assert(pos > 24, 'speed')
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await wait(50)
    assert(mode === 'reader' && at === pos, 'escape from speed')
    await act('back')
    await open(b.id)
    assert(at === pos && doc.marks.some((m) => m.at === 24 && m.note === 'Тест 📖'), 'progress and marks')
    await act('back')
    await act('layout:1')
    assert(
      el('.shelf.list') && getComputedStyle(el('.shelf.list')).gridTemplateColumns.split(' ').length === 1,
      'list layout',
    )
    await act('layout:2')
    assert(el('.shelf.plain') && !el('.cover'), 'compact list without covers')
    await act('layout:0')
    for (const g of books.filter((b) => ['pdf', 'cbz', 'cbr'].includes(b.fmt))) {
      await open(g.id)
      await el('.page').decode()
      assert(doc.pages, 'page image')
      await act('spread')
      if (doc.pages > at + 1) {
        assert(document.querySelectorAll('.page').length === 2, 'image spread')
        await el('.page:last-child').decode()
      }
      await act('spread')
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
