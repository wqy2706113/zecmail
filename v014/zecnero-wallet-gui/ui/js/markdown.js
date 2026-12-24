/* ZMD1 is a signed text convention. Older clients can still read the source.
 * Use the local Marked lexer only. Tokens are untrusted data, never markup. */
(function () {
  'use strict';
  const MD = 'ZMD1\n', LITERAL = 'ZPL1\n';
  const editors = new WeakMap();
  const bytes = new TextEncoder();
  const labels = {
    mode: ['Writing mode', '编辑模式', '작성 모드'],
    text: ['Plain text', '纯文本', '일반 텍스트'],
    live: ['Live preview', '实时预览', '실시간 미리보기'],
    bold: ['Bold', '粗体', '굵게'],
    italic: ['Italic', '斜体', '기울임꼴'],
    quote: ['Quote', '引用', '인용'],
    code: ['Inline code', '行内代码', '인라인 코드'],
    link: ['Link', '链接', '링크'],
    heading: ['Heading', '标题', '제목'],
    fallback: ['Formatting unavailable. Showing plain text.', '排版暂不可用，已显示纯文本。', '서식을 적용할 수 없어 일반 텍스트로 표시합니다.'],
    cancel: ['Cancel', '取消', '취소'],
    view: ['Load IPFS image', '加载 IPFS 图片', 'IPFS 이미지 불러오기'],
    ipfs: ['Your configured node or gateway will receive this CID. It may link this request to your IP address.',
      '已配置的节点或网关将收到此 CID，可能将请求与你的 IP 地址关联。',
      '설정한 노드나 게이트웨이가 이 CID를 수신하며 요청과 IP 주소를 연결할 수 있습니다.'],
    failed: ['Could not load image.', '无法加载图片。', '이미지를 불러오지 못했습니다.'],
    size: ['Formatting limits exceeded. Showing plain text.', '超出格式化限制，已切换为纯文本显示。', '서식 한도를 초과하여 일반 텍스트로 표시합니다.'],
    empty: ['Write some Markdown to see the result here.', '在上方输入 Markdown，即可查看效果。', '위에 Markdown을 입력하면 여기에 표시됩니다.'],
    source: ['View source', '查看原文', '원문 보기']
  };
  function tr(key) {
    const lang = document.documentElement.lang;
    return labels[key][lang === 'zh-CN' ? 1 : lang === 'ko' ? 2 : 0];
  }
  function el(tag, cls, ...children) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    node.append(...children);
    return node;
  }
  function button(label, cls, action) {
    const btn = el('button', cls, label);
    btn.type = 'button';
    btn.addEventListener('click', action);
    return btn;
  }
  // Keep signed data unchanged. Make directional overrides and control codes
  // visible in the reader, including in source and code blocks.
  const safe = value => String(value || '').replace(
    /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '\uFFFD');
  function plain(text) {
    if (typeof text !== 'string') return '';
    if (text.startsWith('ZATT1\n')) text = window.ZAttachments?.read(text)?.text || '';
    return text.startsWith(MD) || text.startsWith(LITERAL) ? text.slice(MD.length) : text;
  }
  const formatted = text => typeof text === 'string' && text.startsWith(MD);
  function encode(field, {trim = false} = {}) {
    const raw = trim ? field.value.trim() : field.value;
    if (!raw.trim()) return raw;
    const state = editors.get(field);
    const prefix = (state?.mode || 'text') !== 'text' ? MD :
      raw.startsWith(MD) || raw.startsWith(LITERAL) || raw.startsWith('ZATT1\n') ? LITERAL : '';
    return state?.attachment ? state.attachment.wrap(prefix + raw) : prefix + raw;
  }
  function reviewImage(cid, load) {
    const dialog = el('dialog', 'zmd-dialog');
    const cancel = button(tr('cancel'), '', () => dialog.close());
    const proceed = button(tr('view'), 'zmd-accept', async event => {
      if (!event.isTrusted || !dialog.open || proceed.disabled) return;
      proceed.disabled = true;
      dialog.close();
      await load();
    });
    dialog.append(el('strong','',tr('view')),el('code','',cid),el('p','',tr('ipfs')),
                  el('div','',cancel,proceed));
    dialog.addEventListener('close', () => dialog.remove(), {once:true});
    document.body.append(dialog);
    dialog.showModal();
    cancel.focus();
  }

  // Lightweight local syntax highlighting for JS, Rust, Python and JSON.
  // Language names from the author are never used as class or element names.
  const keywords = new Set(('as async await break case catch class const continue def else enum export false False fn for from function if impl import in let match mut new None null pub raise return self static struct switch throw trait true True try type use var while yield').split(' '));
  function code(token, spend) {
    const name = String(token.lang || '').split(/\s+/, 1)[0].toLowerCase();
    const target = el('code');
    const block = el('pre', 'zmd-code', target);
    if (!/^(js|javascript|ts|typescript|rust|rs|python|py|json)$/.test(name)) {
      target.textContent = token.text;
      return block;
    }
    const python = name === 'python' || name === 'py';
    const pattern = python
      ? /#[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|\b\d+(?:\.\d+)?\b|\b[a-zA-Z_]\w*/g
      : /\/\/[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|\b\d+(?:\.\d+)?\b|\b[a-zA-Z_]\w*/g;
    let offset = 0;
    for (const match of token.text.matchAll(pattern)) {
      spend();
      const word = match[0];
      const kind = keywords.has(word) ? 'kw' : /^\d/.test(word) ? 'num'
        : /^['"]/.test(word) ? 'str' : /^[#\/]/.test(word) ? 'comment' : '';
      if (!kind) continue;
      target.append(token.text.slice(offset, match.index), el('span', 'zmd-' + kind, word));
      offset = match.index + word.length;
    }
    target.append(token.text.slice(offset));
    return block;
  }
  // The worker only produces data. The main page alone owns DOM creation,
  // URL checks, user gestures and the optional, explicitly approved CID load.
  const containers = new Set(['p','h1','h2','h3','h4','h5','h6','blockquote',
    'strong','em','del','ul','li','thead','tbody','tr','td','th','code']);
  function materialize(data, options, source) {
    if (typeof data !== 'string' || data.length > 65536) throw RangeError();
    let budget = 1200, characters = 16384;
    function spend(amount = 1) {
      if ((budget -= amount) < 0) throw RangeError();
    }
    function value(s) {
      if (typeof s !== 'string' || s.length > 4096 || (characters -= s.length) < 0) throw RangeError();
      return safe(s);
    }
    function walk(parent, nodes, depth = 0) {
      if (depth > 16 || !Array.isArray(nodes) || nodes.length > budget) throw RangeError();
      for (const item of nodes) {
        spend();
        if (typeof item === 'string') { parent.append(value(item)); continue; }
        if (!Array.isArray(item) || typeof item[0] !== 'string') throw TypeError();
        const [kind, body, arg, raw] = item;
        if (containers.has(kind) || kind === 'table' || kind === 'ol') {
          if (item.length !== (kind === 'ol' ? 3 : 2)) throw TypeError();
          const child = el(kind);
          if (kind === 'ol') {
            if (!Number.isInteger(arg) || arg < 0 || arg > 999999999) throw RangeError();
            child.start = arg;
          }
          if (kind === 'tr' && body.length > 32) throw RangeError();
          walk(child, body, depth + 1);
          parent.append(kind === 'table' ? el('div','zmd-table',child) : child);
        } else if ((kind === 'br' || kind === 'hr') && item.length === 1) {
          parent.append(el(kind));
        } else if (kind === 'codeblock' && item.length === 3) {
          parent.append(code({text:value(body), lang:value(arg)}, spend));
        } else if (kind === 'text' && item.length === 2) {
          const text = value(body);
          if (!options.tag) parent.append(text);
          else for (const bit of text.split(/(#[\p{L}\p{N}_-]+)/gu)) {
            spend();
            parent.append(bit.startsWith('#') && bit.length > 1 ? options.tag(bit) : bit);
          }
        } else if ((kind === 'image' || kind === 'link') && item.length === 4) {
          const href = value(body), label = value(arg), literal = value(raw);
          if (kind === 'link') {
            const url = window.ZLinkSafety?.external(href);
            if (!url) { parent.append(literal); continue; }
            const link = button(label || url.hostname, 'zmd-link', event => {
              if (event.isTrusted && link.isConnected) window.ZLinkSafety.review(url, label);
            });
            link.append(el('span','', ' ↗ ' + url.hostname));
            parent.append(link);
          } else {
            const cid = /^ipfs:\/\/(bafkrei[a-h][a-z2-7]{50}[aeimquy4])$/.exec(href)?.[1];
            if (!cid || !source.includes(href) || options.private !== false || !options.onImage) {
              parent.append(literal);
              continue;
            }
            const thumb = button(tr('view') + (label ? ' · ' + label : ''), 'zmd-link', event => {
              if (!event.isTrusted || !thumb.isConnected) return;
              reviewImage(cid, async () => {
                if (!thumb.isConnected) return;
                try { await options.onImage(cid); } catch (_) { thumb.textContent = tr('failed'); }
              });
            });
            parent.append(thumb);
          }
        } else throw TypeError();
      }
    }
    const result = document.createDocumentFragment();
    walk(result, JSON.parse(data));
    if (!result.hasChildNodes()) throw TypeError();
    return result;
  }

  const readers = new WeakMap();
  let suspended = false;
  function plainOnly() {
    if (suspended) return true;
    if (window.ZMarkdownPreference) return window.ZMarkdownPreference.plain();
    try { return localStorage.getItem('zecmail.markdown.plain.v1') === '1'; }
    catch (_) { return true; }
  }
  function render(wire, options = {}) {
    const attachment = typeof wire === 'string' && wire.startsWith('ZATT1\n');
    const record = attachment ? window.ZAttachments?.read(wire) : null;
    if (attachment && !record) return el('div', 'zmd-muted', 'ZATT1 · ×');
    const payload = record ? record.text : wire;
    const text = safe(plain(payload));
    const root = el('div', 'zmd-plain', text);
    const viewer = record && !options.preview ? record.view(options) : null;
    if (viewer) root.append(viewer);
    if (!formatted(payload)) return root;
    root.classList.add('zmd-managed');
    let cancel;
    function replace(state, ...parts) {
      root.classList.toggle('zmd-content', state === 'formatted');
      root.classList.toggle('zmd-plain', state !== 'formatted');
      root.dataset.zmd = state;
      if (viewer) parts.push(viewer);
      root.replaceChildren(...parts);
    }
    function update() {
      cancel?.();
      if (plainOnly()) return replace('plain',text);
      if (text.length > 4096 || bytes.encode(text).length > 4096 ||
          /[>*_~\x60\[\]()|\\]{64}/.test(text) ||
          text.split('\n').some(line => line.split('|').length > 32)) {
        return replace('limit', el('div','zmd-muted',tr('size')),text);
      }
      const fallback = () => replace('fallback',el('div','zmd-muted',tr('fallback')),text);
      if (!window.ZMarkdownSandbox) return fallback();
      replace('pending',text);
      cancel = window.ZMarkdownSandbox.parse(text, () => root.isConnected && !plainOnly(), data => {
        try {
          const result = materialize(data, options, text);
          if (!options.preview) result.append(el('details','zmd-source',
            el('summary','',tr('source')), el('pre','',text)));
          replace('formatted',result);
        } catch (_) { fallback(); }
      });
    }
    readers.set(root,update);
    update();
    return root;
  }
  function editor(field, options = {}) {
    if (editors.has(field)) return editors.get(field);
    const state = {mode:'text', reset:() => {
      state.attachment?.clear();
      select('text');
    }};
    editors.set(field, state);
    const modes = el('div', 'zmd-modes');
    modes.setAttribute('role', 'group');
    modes.setAttribute('aria-label', tr('mode'));
    const tools = el('div', 'zmd-tools');
    const bar = el('div', 'zmd-bar', modes, tools);
    const preview = el('div', 'zmd-preview');
    const entries = ['text', 'Markdown', 'live'];
    const tabs = entries.map(mode => button(mode === 'Markdown' ? mode : tr(mode), '', () => {
      if (field.disabled || field.readOnly) return;
      select(mode);
      field.focus();
    }));
    modes.append(...tabs);
    const formats = [
      ['heading', 'H', '## ', ''], ['bold', 'B', '**', '**'], ['italic', 'I', '*', '*'],
      ['quote', '❝', '> ', ''], ['code', '<>', '`', '`'], ['link', '↗', '[', '](https://)']
    ];
    for (const [type, icon, start, end] of formats) {
      const format = button(icon, 'zmd-' + type, () => {
        if (field.disabled || field.readOnly) return;
        const a = field.selectionStart, b = field.selectionEnd;
        const prefix = !end && a && field.value[a - 1] !== '\n' ? '\n' + start : start;
        if (field.maxLength >= 0 && field.value.length + prefix.length + end.length > field.maxLength) return;
        field.setRangeText(prefix + field.value.slice(a, b) + end, a, b, 'end');
        field.focus();
        field.setSelectionRange(a + prefix.length, b + prefix.length);
        field.dispatchEvent(new Event('input', {bubbles:true}));
      });
      format.title = tr(type);
      format.setAttribute('aria-label', tr(type));
      tools.append(format);
    }
    let pending;
    function refresh() {
      clearTimeout(pending);
      preview.replaceChildren();
      if (state.mode !== 'live') return;
      // Bound preview work even for text pasted before the wire-size check.
      if (field.value.length > 4096) {
        preview.append(el('span', 'zmd-muted', tr('size')));
        return;
      }
      pending = setTimeout(() => {
        if (suspended || !preview.isConnected) return;
        const wire = encode(field, options);
        preview.replaceChildren(wire.trim()
          ? render(wire, {...options, preview:true}) : el('span', 'zmd-muted', tr('empty')));
      }, 85);
    }
    function select(mode) {
      const before = state.mode;
      state.mode = mode;
      tabs.forEach((tab, index) => tab.setAttribute('aria-pressed', String(entries[index] === mode)));
      tools.hidden = mode === 'text';
      preview.hidden = mode !== 'live';
      field.classList.toggle('zmd-edit', mode !== 'text');
      if ((before === 'text') !== (mode === 'text')) {
        // Changing signed bytes must invalidate any open fee/send preview.
        field.dispatchEvent(new Event('input', {bubbles:true}));
      } else refresh();
    }
    field.before(bar);
    field.after(preview);
    if (options.private && (options.mail || options.group)) {
      state.attachment = window.ZAttachments?.bind(field, options);
    }
    field.addEventListener('input', refresh);
    select('text');
    return state;
  }
  function closeDialogs() {
    document.querySelectorAll('dialog.zmd-dialog').forEach(d => d.close());
  }
  function stop() {
    closeDialogs();
    window.ZMarkdownSandbox?.stop();
  }
  window.addEventListener('zecmail-markdown-preference', () => {
    stop();
    document.querySelectorAll('.zmd-managed').forEach(node => readers.get(node)?.());
  });
  function suspend() {
    suspended = true;
    stop();
    document.querySelectorAll('.zmd-preview').forEach(node => node.replaceChildren());
  }
  window.addEventListener('pagehide',suspend);
  window.addEventListener('zecmail-session-unavailable',suspend);
  function resume() {
    if (!suspended) return;
    suspended = false;
    document.querySelectorAll('.zmd-managed').forEach(node => readers.get(node)?.());
  }
  // A temporary probe failure also ends a session. Resume on the next
  // successful wallet probe, never on a preference change alone.
  window.addEventListener('zecmail-inbox-available', resume);
  window.addEventListener('pageshow',event => { if (event.persisted) resume(); });
  window.ZMarkdown = Object.freeze({editor, encode, plain, render, formatted});
})();
