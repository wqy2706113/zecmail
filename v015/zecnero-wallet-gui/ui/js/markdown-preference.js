// A device-local reading preference shared by mail and community. This module
// never touches an editor, signed source, wallet, or application IPC.
(() => {
  'use strict';
  const key = 'zecmail.markdown.plain.v1';
  const language = {
    en: ['Markdown', 'On', 'Off', 'Markdown formatting',
      'Show plain text in mail and community. Your drafts and sent text stay the same.',
      'Show Markdown formatting in mail and community. Your drafts and sent text stay the same.',
      'Could not save this setting. It applies to this page only.'],
    'zh-CN': ['Markdown', '开', '关', 'Markdown 格式显示',
      '在邮件和社区显示纯文本。草稿和发送内容保持不变。',
      '在邮件和社区显示 Markdown 格式。草稿和发送内容保持不变。',
      '无法保存显示设置，此次切换仅对当前页面生效。'],
    ko: ['마크다운', '켬', '끔', '마크다운 서식 표시',
      '메일과 커뮤니티에서 일반 텍스트로 봅니다. 초안과 전송 내용은 그대로 유지됩니다.',
      '메일과 커뮤니티에서 마크다운 서식을 표시합니다. 초안과 전송 내용은 그대로 유지됩니다.',
      '설정을 저장할 수 없어 현재 페이지에만 적용됩니다.']
  };
  const toolbar = document.querySelector('#toolbar, main > header');
  if (!toolbar || document.getElementById('markdown-preference')) return;
  const button = document.createElement('button');
  button.type = 'button';
  button.id = 'markdown-preference';
  button.setAttribute('role', 'switch');
  const label = document.createElement('span');
  const state = document.createElement('span');
  const note = document.createElement('p');
  note.id = 'markdown-preference-note';
  note.setAttribute('role', 'status');
  button.append(label, state);
  toolbar.insertBefore(button, toolbar.querySelector('#sync, .header-actions'));
  toolbar.after(note);

  let plain = false, saved = true;
  const read = () => localStorage.getItem(key) === '1';
  // Match the renderer's safe default when the WebView denies local storage.
  try { plain = read(); } catch (_) { plain = true; saved = false; }
  window.ZMarkdownPreference = Object.freeze({plain: () => plain});

  function paint() {
    const [name, on, off, accessible, disable, enable, temporary] =
      language[document.documentElement.lang] || language.en;
    label.textContent = name;
    state.textContent = plain ? off : on;
    button.setAttribute('aria-label', accessible);
    button.setAttribute('aria-checked', String(!plain));
    button.title = plain ? enable : disable;
    note.hidden = saved;
    note.textContent = saved ? '' : temporary;
  }
  function announce() {
    window.dispatchEvent(new CustomEvent('zecmail-markdown-preference', {
      detail: {plain, persisted: saved}
    }));
  }
  function sync() {
    let next;
    try { next = read(); } catch (_) { return; }
    const changed = next !== plain;
    if (!changed && saved) return;
    plain = next;
    saved = true;
    paint();
    if (changed) announce();
  }
  button.addEventListener('click', () => {
    plain = !plain;
    try {
      if (plain) localStorage.setItem(key, '1');
      else localStorage.removeItem(key);
      saved = read() === plain;
    } catch (_) { saved = false; }
    paint();
    announce();
  });
  window.addEventListener('storage', event => {
    if (event.key !== key && event.key !== null) return;
    try { if (event.storageArea !== localStorage) return; } catch (_) { return; }
    // Re-read the latest value if several windows toggled in quick succession.
    sync();
  });
  window.addEventListener('pageshow', event => { if (event.persisted && saved) sync(); });
  window.addEventListener('zecmail-language-change', paint);
  paint();
  // A reader may have rendered before this deferred script was loaded.
  if (plain) announce();
})();
