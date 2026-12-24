/* One expanded story per list. Only the event ID travels on the in-memory
 * navigation stack. Previews never construct a gallery or load a thumbnail. */
(function () {
  'use strict';

  window.communityReading = function ({ el, button, icon, t, view, fill, release }) {
    let active;
    const collapse = t('Collapse post');
    function mount(article, post, fallback) {
      const panel = el('div', 'post-body');
      panel.id = 'post-body-' + post.id;
      const toggle = button('', change, 'post-toggle');
      toggle.setAttribute('aria-controls', panel.id);
      // Also bound the accessible button name for stories without line breaks.
      const line = Array.from(ZMarkdown.plain(post.text || fallback).trim().split(/[\n\r]/, 1)[0]);
      const snippet = el('span', 'post-snippet', line.length > 160
        ? line.slice(0, 160).join('') + '…' : line.join(''));
      snippet.dir = 'auto';
      const label = el('span');
      const hint = el('span', 'post-hint', label, icon('chevron'));
      if (post.kind === 'repost') toggle.append(icon('repost'));
      toggle.append(snippet);
      if (post.media.length) {
        const images = el('span', 'post-images', icon('image'), String(post.media.length));
        images.setAttribute('aria-label', t('Attached images') + ' · ' + post.media.length);
        toggle.append(images);
      }
      toggle.append(hint);
      article.append(toggle, panel);

      function display(open) {
        article.classList.toggle('reading', open);
        toggle.setAttribute('aria-expanded', String(open));
        toggle.title = open ? collapse : t('Read full post');
        label.textContent = toggle.title;
        panel.hidden = !open;
        if (open) {
          active = display;
          fill(panel, post);
          const end = button(collapse, change, 'post-collapse', 'chevron');
          end.setAttribute('aria-controls', panel.id);
          panel.append(end);
        } else if (panel.hasChildNodes()) {
          release(panel);
          panel.replaceChildren();
          active = undefined;
        }
      }
      function change() {
        const opening = panel.hidden;
        const before = article.getBoundingClientRect().top;
        if (opening && active) active(false);
        view.expanded = opening ? post.id : null;
        display(opening);
        toggle.focus({preventScroll: true});
        // Closing a long card above the clicked one changes its document offset.
        // Anchor the selected card, and return to its header after a long read.
        const ceiling = Math.max(12, innerHeight - 220);
        const target = Math.max(12, opening ? Math.min(before, ceiling) : before);
        scrollBy(0, article.getBoundingClientRect().top - target);
      }
      article.addEventListener('click', event => {
        if (!panel.hidden || event.target.closest('button, a, input, select, textarea')) return;
        if (!window.getSelection()?.isCollapsed) return;
        toggle.click();
      });
      const current = view.expanded === undefined && view.kind === 'thread' ? view.id : view.expanded;
      display(post.id === current);
    }
    return mount;
  };
})();
