'use strict'
// A local-only speed reader. Cursor indices stay in JS UTF-16, exactly like
// regular WebView book positions. Only settings cross the speedGet/Set bridge.
const speedTools = (() => {
  const clamp = (n, min, max) => Math.min(max, Math.max(min, n))
  const groups = {
    'Темп': {
      wpm: ['Слов в минуту', 350, 60, 3000, 1],
      mode: ['Подача текста', 'rsvp', { rsvp: 'По слову', phrase: 'Фраза', focus: 'Фокус' }],
      words_per_fixation: ['Слов за фиксацию', 1, 1, 7, 1],
      smart_chunking: ['Сохранять смысловые группы', true],
      adaptive_chunk_size: ['Укорачивать сложные фразы', true],
      pacing_mode: ['Ритм', 'smart', { constant: 'Ровный', smart: 'Умный', deep: 'Вдумчивый' }],
      gradual_acceleration: ['Плавный разгон', true],
      acceleration_seconds: ['Время разгона', 5, 1, 20, 1, 'с'],
      acceleration_start_percent: ['Начальная скорость', 72, 45, 100, 1, '%'],
    },
    'Паузы': {
      micro_pauses_enabled: ['Паузы на знаках препинания', true],
      sentence_pause_ms: ['Конец предложения', 170, 0, 700, 5, 'мс'],
      clause_pause_ms: ['Запятая, двоеточие, тире', 65, 0, 350, 5, 'мс'],
      adaptive_sentence_pause: ['Дополнительная пауза после длинных предложений', true],
      sentence_length_bonus_ms: ['Максимальная прибавка', 120, 0, 400, 5, 'мс'],
      paragraph_pause: ['Паузы между абзацами', true],
      paragraph_pause_ms: ['Конец абзаца', 260, 0, 1200, 10, 'мс'],
      long_word_slowdown_percent: ['Замедление на сложных словах', 18, 0, 60, 1, '%'],
      auto_rewind_after_pause: ['После перерыва повторять предложение', true],
      auto_rewind_threshold_seconds: ['Длительность перерыва', 8, 3, 60, 1, 'с'],
      image_pause_ms: ['Показ иллюстрации', 2800, 500, 12000, 100, 'мс'],
      chapter_intro_ms: ['Заставка главы', 1800, 0, 8000, 100, 'мс'],
    },
    'Шрифт': {
      font_mode: ['Гарнитура', 'sans', {system:'Системная', serif:'С засечками', sans:'Без засечек', mono:'Моноширинная', jetbrains_nerd:'JetBrains Mono Nerd Font'}],
      font_size_sp: ['Размер', 54, 24, 104, 1, 'пкс'],
      fixed_font_size: ['Фиксированный размер', true],
      auto_fit_text: ['Подгонка по ширине', true],
      min_font_size_sp: ['Минимальный размер', 24, 16, 104, 1, 'пкс'],
      font_weight: ['Насыщенность', 650, 300, 900, 50],
      letter_spacing_sp: ['Межбуквенный интервал', 0, -2, 6, 0.1, 'пкс'],
      max_lines: ['Строк во фразе', 1, 1, 3, 1],
      line_height_multiplier: ['Межстрочный интервал', 1.16, 1, 1.8, 0.01, '×'],
      text_width_fraction: ['Ширина зоны чтения', 0.9, 0.55, 1, 0.01, 'доля'],
    },
    'Фокус': {
      focus_style: ['Выделить', 'character', {character: 'Букву', word: 'Слово'}],
      horizontal_focus_fraction: ['Положение по горизонтали', 0.3, 0.18, 0.5, 0.01, 'доля'],
      vertical_position: ['Положение по вертикали', 0.5, 0.25, 0.75, 0.01, 'доля'],
      show_guide: ['Направляющая', true],
      guide_style: ['Вид направляющей', 'ticks', {ticks: 'Метки', line: 'Линия', brackets: 'Скобки'}],
      show_focus_ticks: ['Поперечные штрихи', true],
      guide_height_fraction: ['Длина', 0.4, 0.15, 0.8, 0.01, 'доля'],
      guide_width_dp: ['Толщина', 1, 0.5, 4, 0.1, 'пкс'],
      focus_band_enabled: ['Полоса фокуса', false],
      focus_band_alpha: ['Непрозрачность полосы', 0.08, 0.02, 0.35, 0.01, 'доля'],
      use_reader_theme: ['Цвета из темы книги', false],
      text_color_argb: ['Текст', '#f4f4f4'],
      focus_color_argb: ['Акцент', '#ff5d73'],
      background_color_argb: ['Фон', '#050507'],
      guide_color_argb: ['Направляющая', '#ffffff'],
    },
    'Экран': {
      show_progress: ['Прогресс чтения', true],
      progress_mode: ['На шкале', 'chapter', {chapter:'Глава', book:'Книга', both:'Глава и книга'}],
      lower_segment_mode: ['Под словом', 'current', {off:'Ничего', current:'Текущая фраза', context:'Контекст'}],
      context_opacity: ['Непрозрачность контекста', 0.45, 0.08, 1, 0.01, 'доля'],
      reedy_flow_enabled: ['Показывать следующие слова справа', true],
      peripheral_words: ['Следующих слов', 3, 0, 6, 1],
      show_pause_preview: ['На паузе показывать текст с выбором слова', true],
      pause_context_enabled: ['Краткий контекст вместо предпросмотра', true],
      tap_to_toggle: ['Щелчок по тексту запускает чтение и ставит на паузу', true],
      volume_keys_enabled: ['Управление через Page Up, Page Down и доступные кнопки громкости', true],
    },
    'Голос': {
      narration_voice_id: ['Голос на устройстве', ''],
      narration_rate: ['Скорость речи', 1, 0.5, 2, 0.05, '×'],
      narration_pitch: ['Высота голоса', 1, 0.5, 2, 0.05, '×'],
    },
  }
  const fields = Object.assign({}, ...Object.values(groups))
  const defaultValues = () => Object.fromEntries(Object.entries(fields).map(([k, spec]) => [k, spec[1]]))
  const config = defaultValues()
  const voices = () => window.speechSynthesis?.getVoices?.().filter(v => v.localService === true) || []
  const preset = {
    constant: [false, 0, 0, 0, 0],
    smart: [true, 170, 65, 260, 18],
    deep: [true, 230, 95, 380, 28],
  }
  const minimum = m => ({rsvp: 1, phrase: 2, focus: 3})[m]
  function normalize(value) {
    const out = defaultValues()
    for (const [k, [, base, min, max, step]] of Object.entries(fields)) {
      const v = value?.[k]
      if (typeof v !== typeof base) continue
      if (typeof base === 'number') {
        if (Number.isFinite(v)) out[k] = clamp(step >= 1 ? Math.round(v) : v, min, max)
      } else if (typeof base === 'boolean' || (min && Object.hasOwn(min, v)) ||
                 (k === 'narration_voice_id' && v.length <= 512) || (!min && /^#[\da-f]{6}$/i.test(v))) out[k] = v
    }
    out.min_font_size_sp = Math.min(out.min_font_size_sp, out.font_size_sp)
    out.words_per_fixation = out.mode === 'rsvp' ? 1 : Math.max(minimum(out.mode), out.words_per_fixation)
    return out
  }
  function migrate(old, wpm) {
    if (!old || old.words == null) return {wpm}
    return {
      wpm, words_per_fixation: old.words, mode: old.words > 1 ? 'phrase' : 'rsvp',
      smart_chunking: true, adaptive_chunk_size: false, use_reader_theme: true,
      guide_style: old.guide, show_guide: old.guide !== 'off', show_focus_ticks: old.guide !== 'line',
      lower_segment_mode: old.context ? 'context' : 'off', reedy_flow_enabled: false,
      show_pause_preview: false, pause_context_enabled: old.context,
      micro_pauses_enabled: old.pauses, paragraph_pause: old.pauses,
      long_word_slowdown_percent: old.difficult ? 60 : 0,
      gradual_acceleration: old.warmup, acceleration_seconds: 10, acceleration_start_percent: 60,
      auto_rewind_after_pause: old.rewind, auto_rewind_threshold_seconds: 10,
      narration_rate: old.rate, narration_voice_id: old.voice,
    }
  }
  const cache = 'omni-book-speed-v1'
  let writing = Promise.resolve()
  function publish() {
    // Per-book WPM never becomes the global default in either window.
    const value = {...config, wpm: profile?.defaults.wpm ?? pref.wpm}
    try { localStorage.setItem(cache, JSON.stringify(value)) } catch {}
    writing = writing.then(() => call('speedSet', {value})).catch(() =>
      notice('Не удалось передать настройки скорочтения в отдельное окно'))
    return writing
  }
  async function load() {
    await writing
    let value, available = true
    try { value = await call('speedGet') }
    catch { available = false; notice('Используются настройки скорочтения этого окна') }
    const first = available && !value
    if (!value) {
      try {
        value = JSON.parse(localStorage.getItem(cache)) ||
          migrate(JSON.parse(localStorage.getItem('omni-book-reading-tools')), profile?.defaults.wpm ?? pref.wpm)
      } catch {}
    }
    Object.assign(config, normalize(value))
    if (profile) {
      profile.defaults.wpm = config.wpm
      config.wpm = pref.wpm
    } else pref.wpm = config.wpm
    if (first) return publish()
  }


  // Navigate by source offsets, never by the length of the visual strings.
  const unquote = s => s.replace(/[»”’"')\]}]+$/u, '')
  const core = s => s.replace(/^[“”«»()[\]{}'",;:.!?…—–]+|[“”«»()[\]{}'",;:.!?…—–]+$/gu, '')
  const abbreviation = /^(?:[a-zа-яё]|т\.[дпек]|и\.т\.[дп]|гг|стр|рис|табл|см|им|ул|кв|корп|ред|пер|ок|проф|доц|акад|тов|г-н|г-жа)\.$/iu
  const weak = new Set('а без в во для до за и из к как ко на не ни но о об от по при с со у что чтобы если когда или'.split(' '))
  function sentenceEnd(token) {
    const s = unquote(token)
    return /[!?…]$/u.test(s) || (s.endsWith('.') && !abbreviation.test(s) && !/\d\.\d/u.test(s))
  }
  const clauseEnd = token => /[,;:—–-]$/u.test(unquote(token))
  function wordEnd(text, start, end, options = config) {
    if (options.mode === 'rsvp') return end
    const list = [text.slice(start, end)]
    const offsets = [end]
    const next = /[^\S\r\n]+(\S+)/uy
    next.lastIndex = end
    while (list.length < 7) {
      const match = next.exec(text)
      if (!match) break
      list.push(match[1])
      offsets.push(next.lastIndex)
    }
    let count = options.words_per_fixation
    if (options.adaptive_chunk_size) {
      const sample = list.slice(0, count).map(core)
      const length = sample.reduce((n, token) => n + token.length, 0) / sample.length
      const complex = sample.some(s => s.length >= 13 || /[\d/@]|^http/i.test(s))
      const deep = options.pacing_mode === 'deep'
      if (complex || length >= (deep ? 7 : 8.5)) count--
      if (deep && length >= 10) count--
      if (!deep && !complex && length <= 4.2 && list.length > count) count++
    }
    count = Math.min(list.length, Math.max(2, count))
    if (options.smart_chunking) {
      for (let i = 0; i < count; i++) {
        if (sentenceEnd(list[i]) || ((count <= 2 || i > 0) && clauseEnd(list[i]))) return offsets[i]
      }
      if (list[count] && weak.has(core(list[count - 1]).toLowerCase())) count++
    }
    return offsets[count - 1]
  }
  function sentence(text, from, direction) {
    if (direction > 0) {
      const re = /\S+/gu
      re.lastIndex = from
      for (let m; (m = re.exec(text));) {
        const next = skipSpace(text, re.lastIndex)
        if (sentenceEnd(m[0]) || text.slice(re.lastIndex, next).includes('\n'))
          return next < text.length ? next : from
      }
      return from
    }
    // Jump to this sentence's beginning first, then to the previous one.
    let p = wordStart(text, from, 0)
    while (p > 0) {
      const prev = wordStart(text, p, 0)
      const token = text.slice(prev, p)
      if (token.includes('\n') || sentenceEnd(token.trim())) break
      p = prev
    }
    return p
  }
  const history = []
  function previousWord(text, start) {
    if (text === doc?.body && history.at(-1)?.to === start) return history.pop().from
    if (!start || config.mode === 'rsvp') return wordStart(text, start, 0)
    let p = start
    for (let n = 0; n < config.words_per_fixation && p; n++) {
      const prev = wordStart(text, p, 0)
      const token = text.slice(prev, p)
      if (n && (token.includes('\n') || (config.smart_chunking && sentenceEnd(token.trim())))) break
      p = prev
    }
    return p
  }
  function effectiveWpm(target, elapsed, opts = config) {
    if (!opts.gradual_acceleration) return target
    const t = clamp(elapsed / (1000 * opts.acceleration_seconds), 0, 1)
    const start = opts.acceleration_start_percent / 100
    return Math.max(60, Math.round(target * (start + (1 - start) * t * t * (3 - 2 * t))))
  }
  function wordDelay(text, start, end, wpm, opts = config) {
    const tokens = text.slice(start, end).split(/\s+/u)
    const base = 60000 / wpm
    if (opts.pacing_mode === 'constant') return clamp(base * tokens.length, 25, 3000)
    const deep = opts.pacing_mode === 'deep'
    const weight = deep ? 1.3 : 1
    let units = 0
    for (const token of tokens) {
      const s = core(token), n = s.length
      const scale = n <= 7 ? 0 : n <= 11 ? 0.45 : n <= 16 ? 0.90 : 1.35
      units += (n <= 3 ? 0.92 : 1) + weight * scale * opts.long_word_slowdown_percent / 100
      if (/\d/u.test(s)) units += 0.1 * weight
      if (n >= 3 && (s.match(/\p{Lu}/gu) || []).length * 3 >= n * 2) units += 0.08 * weight
      if (/[/@]|^http/i.test(s)) units += 0.16 * weight
      if (/[^\p{L}\p{N}–—-]/u.test(s)) units += 0.04 * weight
    }
    const last = unquote(tokens.at(-1))
    let delay = 0
    if (opts.micro_pauses_enabled) {
      if (sentenceEnd(last)) {
        delay = opts.sentence_pause_ms * (last.endsWith('…') ? 1.25 : /[!?]$/.test(last) ? 1.1 : 1)
        if (opts.adaptive_sentence_pause) {
          const recent = text.slice(Math.max(0, end - 1600), end).trim().split(/\s+/u)
          let count = 1
          while (count < recent.length && count < 36 && !sentenceEnd(recent.at(-count - 1))) count++
          delay += clamp((count - 10) / 26, 0, 1) * opts.sentence_length_bonus_ms
        }
      } else if (clauseEnd(last)) delay = opts.clause_pause_ms * (/[;:]$/.test(last) ? 1.25 : last.endsWith(',') ? 1 : 0.8)
    }
    if (opts.paragraph_pause && text.slice(end, skipSpace(text, end)).includes('\n'))
      delay += opts.paragraph_pause_ms
    return clamp(Math.floor(base * units + delay * (deep ? 1.28 : 1)), 25, 4500)
  }
  const segmenter = typeof Intl.Segmenter === 'function' && new Intl.Segmenter('ru', {granularity:'grapheme'})
  function emphasized(word, whole) {
    const letters = segmenter ? Array.from(segmenter.segment(word), g => g.segment) : Array.from(word)
    const front = Math.max(0, letters.findIndex(s => !/^[“”«»([{'"]$/u.test(s)))
    let n = letters.length - front
    while (n > 1 && /^[“”«»)\]}'",;:.!?…]$/u.test(letters[front + n - 1])) n--
    const middle = Math.min(letters.length - 1, front + (n <= 1 ? 0 : n <= 5 ? 1 : n <= 9 ? 2 : n <= 13 ? 3 : 4))
    const result = esc(letters.slice(0, middle).join('')) + '<b>' + esc(letters[middle]) + '</b>' + esc(letters.slice(middle + 1).join(''))
    return whole ? '<strong>' + result + '</strong>' : result
  }
  function tokensHTML(words, opts) {
    const center = words.join(' ').length / 2
    let cursor = 0, best = Infinity, index = 0
    words.forEach((s, i) => {
      const distance = Math.abs(center - cursor - s.length / 2)
      if (distance < best) { best = distance; index = i }
      cursor += s.length + 1
    })
    return words.map((w, i) => i === index ? emphasized(w, opts.focus_style === 'word')
      : opts.mode === 'focus' ? '<span class="rs-muted">' + esc(w) + '</span>' : esc(w)).join(' ')
  }


  // Both the preview and the reading screen use the same measured word and
  // guide. Keep the fixation stationary even when a pause adds extra text.
  const template = '<div class="rs-band"></div><div class="rs-guide"></div>' +
    '<div class="rs-tokens"></div><div class="rs-next"></div><div class="rs-sub"></div>'
  const fonts = {
    sans: 'Arial, sans-serif', serif: 'Georgia, serif', system: 'var(--ui)',
    mono: 'Menlo, Consolas, monospace', jetbrains_nerd: '"JetBrainsMono Nerd Font", "JetBrains Mono", monospace',
  }
  function draw(stage, text, from, to, o, preview) {
    const phrase = text.slice(from, to).trim().split(/\s+/u)
    const word = stage.querySelector('.rs-tokens')
    const guide = stage.querySelector('.rs-guide')
    const band = stage.querySelector('.rs-band')
    const next = stage.querySelector('.rs-next')
    const extra = stage.querySelector('.rs-sub')
    const w = stage.clientWidth, h = stage.clientHeight
    const single = o.mode === 'rsvp'
    const ratio = preview ? 0.62 : 1
    const lineLimit = single ? 1 : o.max_lines
    const width = w * o.text_width_fraction
    const cx = w * (single ? o.horizontal_focus_fraction : 0.5)
    let size = ratio * o.font_size_sp * (single ? 1 : o.mode === 'phrase' ? 0.9 : 0.86)
    const guideStyle = o.guide_style
    const ink = o.use_reader_theme ? 'var(--ink)' : o.focus_color_argb
    stage.style.setProperty('--rs-accent', ink)
    stage.style.setProperty('--rs-fade', o.context_opacity)
    stage.style.background = o.use_reader_theme ? 'var(--paper)' : o.background_color_argb
    stage.style.color = o.use_reader_theme ? 'var(--text)' : o.text_color_argb
    stage.style.fontFamily = fonts[o.font_mode]
    Object.assign(word.style, {
      fontWeight: o.font_weight, fontSize: size + 'px', lineHeight: o.line_height_multiplier,
      letterSpacing: o.letter_spacing_sp * ratio + 'px', whiteSpace: lineLimit === 1 ? 'nowrap' : 'normal',
      maxWidth: lineLimit === 1 ? 'none' : width + 'px', left:'0', transform:'none',
    })
    word.innerHTML = tokensHTML(phrase, o)
    const focus = word.querySelector('b')
    if (!focus || !w || !h) return
    const fix = () => focus.offsetLeft + focus.offsetWidth / 2
    const scale = () => Math.min(
      1, single ? Math.min(width / Math.max(1,word.offsetWidth), (cx - 6) / Math.max(1, fix()), (w - cx - 6) / Math.max(1, word.offsetWidth - fix())) : width / Math.max(1, word.scrollWidth),
      h * 0.7 / Math.max(1, word.offsetHeight))
    if (!o.fixed_font_size && o.auto_fit_text) {
      const min = Math.min(size, o.min_font_size_sp * ratio)
      // Use the physical layout to respect the chosen typeface and diacritics.
      for (let i = 0; i < 6; i++) {
        const factor = Math.min(scale(), (size * o.line_height_multiplier * lineLimit + 1) / word.offsetHeight)
        if (factor >= 1 || size <= min) break
        size = Math.max(min, size * Math.min(factor, 0.94))
        word.style.fontSize = size + 'px'
      }
    }
    // A very long token must still be fully visible with fixed-size text.
    const fit = Math.max(0, scale())
    const wordH = word.offsetHeight * fit
    const x = single ? cx - fix() * fit : (w - word.offsetWidth * fit) / 2
    const cy = clamp(h * o.vertical_position, wordH / 2 + 3, h - wordH / 2 - 3)
    word.style.left = x + 'px'
    word.style.top = cy - wordH / 2 + 'px'
    word.style.transform = 'scale(' + fit + ')'
    band.hidden = !o.focus_band_enabled
    Object.assign(band.style, {
      top: cy + 'px', opacity:o.focus_band_alpha, height:wordH + 10 + 'px', width:width + 'px',
    })
    const gap = wordH / 2 + 6
    guide.hidden = !o.show_guide
    const length = Math.max(2, (Math.min(h, preview ? 138 : 500) - 2 * gap) / 2 * o.guide_height_fraction)
    guide.dataset.style = guideStyle
    guide.classList.toggle('rs-ticks', o.show_focus_ticks)
    guide.style.setProperty('--rs-stroke', o.guide_width_dp + 'px')
    guide.style.setProperty('--rs-length', length + 'px')
    guide.style.color = o.use_reader_theme ? 'var(--muted)' : o.guide_color_argb
    Object.assign(guide.style, {left:cx + 'px', top:cy - gap + 'px', height:2 * gap + 'px'})
    const before = text.slice(Math.max(0, from - 240), from).trim().split(/\s+/u)
    const after = text.slice(to, to + 240).trim().split(/\s+/u)
    next.textContent = single && o.reedy_flow_enabled ? after.slice(0, o.peripheral_words).join(' ') : ''
    Object.assign(next.style, {
      left: Math.max(cx, x + word.offsetWidth * fit) + 14 + 'px', top:cy + 'px',
      fontSize:Math.min(size * 0.76, wordH * 0.7) + 'px',
    })
    const context = o.lower_segment_mode === 'context' ||
      (!preview && !playing && !o.show_pause_preview && o.pause_context_enabled)
    extra.innerHTML = context ? esc(before.slice(-4).join(' ')) + ' <b>' + esc(phrase.join(' ')) + '</b> ' +
      esc(after.slice(0, 4).join(' ')) : o.lower_segment_mode === 'current' ? esc(phrase.join(' ')) : ''
    const extraY = cy + gap + (o.show_guide ? length : 0) + 5
    extra.style.top = extraY + 'px'
    extra.hidden = preview || extraY + 22 > h
  }
  function drawAround() {
    const context = el('#rs-preview')
    context.hidden = !config.show_pause_preview
    context.classList.toggle('rs-running', playing)
    if (context.hidden || playing) return
    const first = Math.max(0, at - 315)
    const text = doc.body.slice(first, end + 315)
    let html = ''
    for (const token of text.matchAll(/\S+/gu)) {
      const n = first + token.index
      if (n === first && first && !/\s/u.test(doc.body[first - 1])) continue
      html += button('rsjump:' + n, esc(token[0]), '', n >= at && n < end ? 'rs-here' : '') + ' '
    }
    context.innerHTML = html
    const current = context.querySelector('.rs-here')
    if (current) context.scrollTop = current.offsetTop - context.clientHeight / 2 + current.offsetHeight / 2
  }
  let chapterStats
  function progress() {
    const c = chapter()
    const [label, start] = doc.chapters[c]
    const after = doc.chapters[c + 1]?.[1] ?? doc.body.length
    const fraction = clamp((at - start) / Math.max(1, after - start), 0, 1)
    if (chapterStats?.doc !== doc || chapterStats.index !== c) {
      // Count once per chapter. Never materialize an array for a whole book.
      const scan = /\S+/gu
      scan.lastIndex = start
      let words = 0
      while (scan.lastIndex < after && scan.test(doc.body)) words++
      chapterStats = {doc, index:c, words}
    }
    const sec = Math.ceil(chapterStats.words * (1 - fraction) * 60 / pref.wpm)
    const show = config.progress_mode
    el('#rs-progress').hidden = !config.show_progress
    el('#heading').textContent = label
    el('#where').textContent = (show !== 'book' ? 'Глава ' + Math.round(fraction * 100) + '% · ' : '') +
      (show !== 'chapter' ? 'Книга ' + pct() + '% · ' : '') + 'До конца главы ' +
      (sec >= 60 ? Math.ceil(sec / 60) + ' мин' : sec + ' с')
    const seek = el('#seekWord')
    seek.min = show === 'chapter' ? start : 0
    seek.max = Math.max(+seek.min, (show === 'chapter' ? after : doc.body.length) - 1)
    seek.value = at
    seek.setAttribute('aria-label', show === 'chapter' ? 'Позиция в главе' : 'Позиция в книге')
    el('#rs-chapter').hidden = show !== 'both'
    el('#rs-chapter').value = fraction
    const rate = playing && !useVoice ? effectiveWpm(pref.wpm, performance.now() - startedAt) : pref.wpm
    el('#tempo').textContent = useVoice ? config.narration_rate + ' ×' : rate + ' сл/мин'
  }


  let startedAt = 0, pausedAt = null, playing = false, useVoice = false
  let utterance = null, timer = 0, cue = null, nextImage = 0, intro = -1, heldKey
  function show() {
    if (mode !== 'speed' || !el('#word')) return
    const text = doc.body
    if (!/\s/u.test(text[at])) at = wordStart(text, at + 1, 0)
    at = skipSpace(text, at)
    if (at >= text.length) at = wordStart(text, text.length, 0)
    const re = /\S+/gu
    re.lastIndex = markerEnd(text, at)
    const token = re.exec(text)
    if (!token) return
    at = token.index
    end = useVoice ? re.lastIndex : wordEnd(text, at, re.lastIndex)
    const screen = el('#word')
    screen.style.cursor = config.tap_to_toggle ? 'pointer' : 'default'
    el('#run').innerHTML = playing ? icon('pause') + 'Пауза' : icon('play') + 'Читать'
    el('#rs-voice').classList.toggle('on', useVoice)
    el('#rs-voice').setAttribute('aria-pressed', String(useVoice))
    progress()
    drawAround()
    draw(screen, text, at, end, useVoice ? {...config, mode:'rsvp'} : config, false)
  }
  function resetCues() {
    nextImage = lowerBound((doc.images || []).length, i => doc.images[i][0] >= at)
    intro = at <= doc.chapters[chapter()][1] ? -1 : chapter()
    history.length = 0
    pausedAt = null
  }
  function seek(n) {
    stopReading()
    movePosition(n)
    show()
    resetCues()
    delayedSave()
  }
  function jump(direction) {
    seek(sentence(doc.body, at, direction))
  }
  function step(n) {
    const text = doc.body
    if (n < 0) {
      const prev = previousWord(text, at)
      movePosition(markerEnd(text, prev) >= at && prev ? wordStart(text, prev, 0) : prev)
      intro = chapter()
      nextImage = lowerBound((doc.images || []).length, i => doc.images[i][0] >= at)
    } else {
      const next = skipSpace(text, end)
      if (next >= text.length) {
        stopReading()
        delayedSave()
        notice('Конец книги')
        return false
      }
      history.push({from:at, to:markerEnd(text, next)})
      if (history.length > 512) history.shift()
      movePosition(next)
    }
    pausedAt = null
    show()
    if (!playing) delayedSave()
    else if (Date.now() - clock >= 4000) saveBook().catch(report)
    return true
  }
  function cancelSpeech() {
    if (utterance) {
      utterance = null
      window.speechSynthesis?.cancel()
    }
  }
  function stopReading() {
    if (!playing) return
    playing = false
    clearTimeout(timer)
    cancelSpeech()
    pausedAt = {doc, at, time: performance.now()}
    cue = null
    if (el('#rs-cue')) el('#rs-cue').hidden = true
    if (mode === 'speed') { show(); delayedSave() }
  }
  function leave() {
    stopReading()
    if (heldKey) clearTimeout(heldKey.timer)
    pausedAt = heldKey = chapterStats = null
    useVoice = false
    history.length = 0
  }
  function present(ms, label, src) {
    cue = el('#rs-cue')
    cue.innerHTML = ''
    cue.hidden = false
    if (src) {
      const image = new Image()
      image.alt = label
      image.src = src
      cue.append(image)
    }
    const caption = document.createElement('span')
    caption.textContent = label
    cue.append(caption)
    cue.onclick = dismiss
    timer = setTimeout(dismiss, ms)
  }
  function dismiss() {
    if (!cue || !playing) return
    clearTimeout(timer)
    cue.hidden = true
    cue = null
    schedule()
  }
  function voice() {
    const list = voices()
    return list.find(v => v.voiceURI === config.narration_voice_id || v.name === config.narration_voice_id) || list.find(v => /^ru\b/i.test(v.lang)) || list[0]
  }
  function toggleVoice() {
    stopReading()
    if (!useVoice && (!voice() || !window.SpeechSynthesisUtterance))
      return notice('Нет локального голоса. Установите системный голос для чтения вслух.')
    useVoice = !useVoice
    show()
  }
  // Speak bounded sentences locally. Boundary events follow the spoken word.
  // Never reuse callbacks after a pause, book change, manual seek or exit.
  function narrate() {
    const selected = voice()
    if (!selected) {
      stopReading()
      return notice('Локальный голос недоступен')
    }
    const text = doc.body, from = at
    const limit = Math.min(doc.chapters[chapter() + 1]?.[1] ?? text.length,
      doc.images?.[nextImage]?.[0] ?? text.length, from + 480)
    let to = end
    const next = /[^\S\r\n]+(\S+)/uy
    next.lastIndex = end
    while (to < limit && !sentenceEnd(text.slice(from, to).split(/\s+/u).at(-1))) {
      if (!next.test(text) || next.lastIndex > limit) break
      to = next.lastIndex
    }
    const u = new SpeechSynthesisUtterance(text.slice(from, to))
    utterance = u
    u.voice = selected
    u.lang = selected.lang
    u.rate = config.narration_rate
    u.pitch = config.narration_pitch
    u.onboundary = event => {
      if (utterance !== u || event.name !== 'word' || event.charIndex >= to - from) return
      movePosition(from + event.charIndex)
      show()
      if (Date.now() - clock >= 4000) saveBook().catch(report)
    }
    u.onend = () => {
      if (utterance !== u) return
      utterance = null
      movePosition(wordStart(text, to, from))
      end = to
      if (step(1)) schedule()
    }
    u.onerror = () => {
      if (utterance !== u) return
      stopReading()
      notice('Системный голос не смог прочитать текст')
    }
    window.speechSynthesis.speak(u)
  }
  function schedule() {
    if (!playing || mode !== 'speed') return
    if (intro !== chapter()) {
      intro = chapter()
      if (config.chapter_intro_ms && !useVoice) return present(config.chapter_intro_ms, doc.chapters[intro][0])
    }
    while (doc.images?.[nextImage]?.[0] <= at) {
      const [, src, caption] = doc.images[nextImage++]
      if (src?.startsWith('data:image/png;base64,'))
        return present(config.image_pause_ms, caption || 'Иллюстрация', src)
    }
    if (useVoice) return narrate()
    const wpm = effectiveWpm(pref.wpm, performance.now() - startedAt)
    timer = setTimeout(() => {
      if (playing && step(1)) schedule()
    }, wordDelay(doc.body, at, end, wpm))
  }
  function run() {
    if (playing) return stopReading()
    startedAt = performance.now()
    if (pausedAt?.doc === doc && pausedAt.at === at && config.auto_rewind_after_pause &&
        startedAt - pausedAt.time >= config.auto_rewind_threshold_seconds * 1000) {
      jump(-1)
    }
    pausedAt = null
    playing = true
    show()
    schedule()
  }
  function tempo(n) {
    if (useVoice) config.narration_rate = clamp(Math.round((config.narration_rate + Math.sign(n) * 0.1) * 100) / 100, 0.5, 2)
    else pref.wpm = config.wpm = clamp(pref.wpm + n, 60, 3000)
    theme()
    show()
    return publish()
  }
  function mount() {
    el('#seekWord').oninput = e => seek(Number(e.target.value))
    el('#word').onclick = () => {
      if (config.tap_to_toggle) run()
    }
    el('#word').ondblclick = () => {
      if (!config.tap_to_toggle) run()
    }
    show()
    resetCues()
  }
  // macOS commonly reserves volume keys. Page Up / Down behave the same
  // without touching the operating system's volume or registering global keys.
  function keydown(event) {
    if (!config.volume_keys_enabled || event.metaKey || event.ctrlKey || event.altKey) return false
    const direction = {PageUp:-1, PageDown:1, AudioVolumeUp:-1, AudioVolumeDown:1}[event.key]
    if (!direction) return false
    event.preventDefault()
    if (!event.repeat && !heldKey) {
      heldKey = {key:event.key, timer:setTimeout(() => {
        heldKey = null
        if (mode === 'speed' && !modal.open) jump(direction)
      }, 500)}
    }
    return true
  }
  window.addEventListener('keyup', e => {
    if (!heldKey || heldKey.key !== e.key) return
    clearTimeout(heldKey.timer)
    heldKey = null
    if (mode === 'speed' && !modal.open) run()
  })
  window.addEventListener('blur', () => {
    if (heldKey) clearTimeout(heldKey.timer)
    heldKey = null
  })


  const aliases = {words_per_fixation:'words', gradual_acceleration:'warmup',
    auto_rewind_after_pause:'rewind', long_word_slowdown_percent:'difficult'}
  const id = key => 'opt-' + (aliases[key] || key)
  function field(key, [label, base, min, max, step]) {
    const attr = 'id="' + id(key) + '" data-speed="' + key + '"'
    const value = config[key]
    if (typeof base === 'boolean')
      return '<label class="setting-check"><input type="checkbox" ' + attr + (value ? ' checked' : '') + '>' + label + '</label>'
    if (typeof base === 'number')
      return '<label class="rs-range">' + label + '<input type="range" ' + attr +
        ' min="' + min + '" max="' + max + '" step="' + step + '" value="' + value + '"><output></output></label>'
    if (key === 'narration_voice_id') {
      const list = voices().map(v => [v.name === value || v.voiceURI === value ? value : v.name, v.name + ' · ' + v.lang])
      if (value && !list.some(([id]) => id === value)) list.push([value, value + ' · недоступен'])
      min = Object.fromEntries([['','Автоматически'], ...list])
    }
    const widget = min ? '<select ' + attr + '>' + Object.entries(min).map(([v, name]) =>
      '<option value="' + esc(v) + '"' + (v === value ? ' selected' : '') + '>' + esc(name) + '</option>').join('') +
      '</select>' : '<input type="color" ' + attr + ' value="' + value + '">'
    return '<label class="setting-choice">' + label + widget + '</label>'
  }
  const inputValue = input => input.type === 'checkbox' ? input.checked :
    input.type === 'range' ? Number(input.value) : input.value
  function readForm() {
    const current = {}
    modal.querySelectorAll('[data-speed]').forEach(node => { current[node.dataset.speed] = inputValue(node) })
    return normalize(current)
  }
  function preview() {
    const o = readForm()
    const active = name => el('#' + id(name))
    const blocked = {
      words_per_fixation:o.mode === 'rsvp', adaptive_chunk_size:o.mode === 'rsvp', smart_chunking:o.mode === 'rsvp',
      micro_pauses_enabled:o.pacing_mode === 'constant', paragraph_pause:o.pacing_mode === 'constant',
      long_word_slowdown_percent:o.pacing_mode === 'constant',
      acceleration_seconds:!o.gradual_acceleration, acceleration_start_percent:!o.gradual_acceleration,
      auto_rewind_threshold_seconds:!o.auto_rewind_after_pause,
      sentence_pause_ms:!o.micro_pauses_enabled, clause_pause_ms:!o.micro_pauses_enabled,
      adaptive_sentence_pause:!o.micro_pauses_enabled, sentence_length_bonus_ms:!o.micro_pauses_enabled || !o.adaptive_sentence_pause,
      paragraph_pause_ms:!o.paragraph_pause, auto_fit_text:o.fixed_font_size,
      min_font_size_sp:o.fixed_font_size || !o.auto_fit_text,
      guide_style:!o.show_guide, guide_width_dp:!o.show_guide, guide_height_fraction:!o.show_guide,
      show_focus_ticks:!o.show_guide, focus_band_alpha:!o.focus_band_enabled,
      text_color_argb:o.use_reader_theme, focus_color_argb:o.use_reader_theme,
      guide_color_argb:o.use_reader_theme, background_color_argb:o.use_reader_theme,
      progress_mode:!o.show_progress, peripheral_words:!o.reedy_flow_enabled,
      pause_context_enabled:o.show_pause_preview || o.lower_segment_mode === 'context',
    }
    active('min_font_size_sp').max = o.font_size_sp
    active('words_per_fixation').min = minimum(o.mode)
    if (o.pacing_mode === 'constant') {
      for (const key of ['sentence_pause_ms','clause_pause_ms','adaptive_sentence_pause','sentence_length_bonus_ms','paragraph_pause_ms'])
        blocked[key] = true
    }
    for (const [k,v] of Object.entries(blocked)) active(k).disabled = v
    for (const [key, spec] of Object.entries(fields)) {
      if (typeof spec[1] !== 'number') continue
      const suffix = spec[5] || ''
      active(key).nextElementSibling.value = suffix === 'доля' ? Math.round(o[key] * 100) + ' %' :
        String(o[key]).replace('.', ',') + ' ' + suffix
    }
    const sample = 'Путешествие к северному морю начинается сегодня утром.'
    draw(el('#rs-demo'), sample, 0, wordEnd(sample, 0, sample.indexOf(' '), o), o, true)
  }
  async function settings() {
    stopReading()
    await load()
    const labels = Object.keys(groups)
    const head = labels.map((label, i) => '<button data-rstab="' + i + '" aria-pressed="' + (i === 0) +
      '" class="' + (i ? '' : 'on') + '">' + label + '</button>').join('')
    const panes = Object.values(groups).map((g, i) =>
      '<section class="rs-options"' + (i ? ' hidden' : '') + '>' +
      Object.entries(g).map(([key, spec]) => field(key, spec)).join('') +
      (i === 4 ? '<p>Page Up и Page Down тоже работают. Нажмите для пуска или паузы, удерживайте для перехода между предложениями.</p>' : '') +
      (i === 5 ? '<p>Для чтения вслух нажмите на наушники в окне скорочтения. Доступны только голоса, установленные на устройстве.</p>' : '') +
      '</section>').join('')
    settingsWindow('speed', 'Скорочтение',
      '<div class="rs-head"><div class="rs-stage" id="rs-demo" aria-hidden="true">' + template +
      '</div><div class="rs-tabs">' + head + '</div></div><div id="rs-options">' + panes + '</div>')
    const select = i => {
      modal.querySelectorAll('[data-rstab]').forEach((btn, n) => {
        btn.classList.toggle('on', n === i)
        btn.setAttribute('aria-pressed', String(n === i))
      })
      modal.querySelectorAll('.rs-options').forEach((pane, n) => pane.hidden = n !== i)
      el('dialog .stack').scrollTop = 0
    }
    modal.querySelectorAll('[data-rstab]').forEach((btn, i) => btn.onclick = () => select(i))
    const form = el('#rs-options')
    form.oninput = e => {
      const assign = (k, v) => {
        const input = el('#' + id(k))
        if (input.type === 'checkbox') input.checked = v
        else input.value = v
      }
      const node = e.target
      if (node.dataset.speed === 'pacing_mode') {
        const [enabled, sentence, clause, paragraph, slowdown] = preset[node.value]
        assign('micro_pauses_enabled', enabled)
        assign('gradual_acceleration', enabled)
        assign('long_word_slowdown_percent', slowdown)
        if (enabled) {
          assign('sentence_pause_ms', sentence)
          assign('clause_pause_ms', clause)
          assign('paragraph_pause_ms', paragraph)
        }
      }
      if (node.dataset.speed === 'mode') {
        const count = el('#' + id('words_per_fixation'))
        count.min = minimum(node.value)
        if (node.value === 'rsvp') count.value = 1
      }
      preview()
    }
    form.onchange = save
    preview()
  }
  function save() {
    if (!el('#rs-options')) return
    Object.assign(config, readForm())
    pref.wpm = config.wpm
    theme()
    if (mode === 'speed') show()
    return publish()
  }
  return {load, settings, save, run, leave, mount, show, seek, jump, tempo, toggleVoice,
    stop:stopReading, step, keydown, template, wordEnd, previousWord, wordDelay}
})()

