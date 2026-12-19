/* Only the stable slug goes on the wire. Labels, prompts and drawings stay local. */
(function () {
  'use strict';
  const descriptions = {
    all: ['All boards', 'Browse all public discussions'],
    frequency: ['Frequency', 'Daily life, ideas and open questions', 'What caught your attention today?'],
    'deep-web': ['Deep Web', 'Lesser-known sites, networks and internet culture', 'Which corner of the internet surprised you?'],
    'ghost-files': ['Ghost Files', 'Mysteries, lost media and unusual finds', 'What vanished without a trace? Share the clues and sources.'],
    cypherpunk: ['Cypherpunk', 'Privacy, cryptography, ZMR and decentralization', 'What did you try to protect your privacy?'],
    midnight: ['Midnight', 'Personal stories and late-night conversations', 'What’s on your mind tonight?']
  };
  // Fixed, local line art. Never interpolate author-controlled text into an SVG.
  const marks = {
    all: 'M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1ZM14 17.5h7M17.5 14v7',
    frequency: 'M1.5 11v2M5 7v10M8.5 9v6M12 3v18M15.5 6v12M19 9v6M22.5 11v2',
    'deep-web': 'M1 12Q12-2 23 12 12 26 1 12ZM16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0M12 2v1M12 21v1M12 12h.1',
    'ghost-files': 'M4 21v-11a8 8 0 0 1 16 0v11l-4-3-4 3-4-3-4 3ZM9 10v2M15 10v2',
    cypherpunk: 'M12 1.5 21 7v10l-9 5.5L3 17V7ZM9 9l-3 3 3 3M15 9l3 3-3 3M13 8l-2 8',
    midnight: 'M20.6 14.3A9.5 9.5 0 0 1 9.7 3.4a9 9 0 1 0 10.9 10.9ZM17 2l.9 3.1L21 6l-3.1.9L17 10l-.9-3.1L13 6l3.1-.9Z'
  };
  window.communityBoards = function ({ el, button, icon, t, select }) {
    const boards = CommunityModel.boards;
    const name = slug => t(descriptions[slug][0]);
    const describe = slug => t(descriptions[slug][1]);
    const glyph = slug => icon(slug, marks[slug]);
    const bar = document.getElementById('boards');
    for (const slug of ['all', ...boards]) {
      const entry = button('', () => select(slug), 'board-tile board-' + slug);
      entry.dataset.board = slug;
      entry.title = describe(slug);
      entry.setAttribute('aria-label', name(slug));
      entry.append(glyph(slug), el('strong', '', name(slug)));
      if (name(slug) !== descriptions[slug][0]) {
        const caption = el('small', '', descriptions[slug][0].toUpperCase());
        caption.setAttribute('aria-hidden', 'true');
        entry.append(caption);
      }
      bar.append(entry);
    }

    function render(scope, visible) {
      bar.hidden = !visible;
      for (const tile of bar.children) {
        tile.setAttribute('aria-pressed', String(scope === tile.dataset.board));
      }
      const search = document.querySelector('#search input');
      search.placeholder = t(scope === 'all' ? 'Search people, posts or #topics' : 'Search people or this board');
      search.setAttribute('aria-label', search.placeholder);
    }
    function badge(slug) {
      const btn = button(name(slug), () => select(slug, true), 'post-board board-' + slug);
      btn.title = describe(slug);
      btn.prepend(glyph(slug));
      return btn;
    }
    function destination(field) {
      const picker = el('select');
      picker.id = 'post-board';
      picker.setAttribute('aria-label', t('Post to'));
      for (const slug of boards) picker.append(new Option(name(slug), slug));
      const note = el('span', 'board-note');
      note.id = 'board-note';
      note.setAttribute('aria-live', 'polite');
      field.setAttribute('aria-describedby', note.id);
      const label = el('label', 'board-label', t('Post to'), picker);
      const group = el('div', 'board-destination', label, note);
      function update() {
        const slug = picker.value;
        group.className = 'board-destination board-' + slug;
        note.textContent = slug === 'midnight'
          ? t('Public and linked to your social key. Leave out identifying details.') : describe(slug);
        field.placeholder = t(descriptions[slug][2]);
        field.dispatchEvent(new Event('input'));
      }
      picker.addEventListener('change', update);
      update();
      return group;
    }
    function review(content, raw) {
      const {board, text} = CommunityModel.decodeBoard(raw);
      content.append(el('div', 'board-review board-' + board, glyph(board), name(board),
        el('code', 'wire-marker', raw.slice(0, raw.length - text.length).trimEnd())));
      if (text) content.append(el('p', 'copy', text));
    }
    return { name, render, badge, destination, review };
  };
})();
