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
    copy: ['Copy URL', '复制网址', '주소 복사'],
    manual: ['Select the URL and copy it manually.', '请选中网址后手动复制。', '주소를 선택하고 직접 복사하세요.'],
    leave: ['External link', '外部链接', '외부 링크'],
    caution: ['Check this address before pasting it into your browser. The site may track your visit and IP address. Anyone with clipboard access can read the copied URL.',
      '复制到浏览器前请核实网址。网站可能记录你的访问及 IP 地址，能访问剪贴板的应用可读取复制的网址。',
      '브라우저에 붙여넣기 전에 주소를 확인하세요. 사이트에 방문 기록과 IP 주소가 남을 수 있으며 클립보드에 접근하는 앱이 복사한 주소를 볼 수 있습니다.'],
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
  function external(href) {
    if (typeof href !== 'string' || href.length > 2048 || !/^https:\/\//i.test(href) ||
        /[\s\\\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069\uFFFD]|%(?:00|0a|0d)/i.test(href)) return null;
    try {
      const url = new URL(href);
      if (url.protocol !== 'https:' || url.username || url.password || url.port ||
          !/^[a-z0-9.-]+\.[a-z][a-z0-9-]*$/i.test(url.hostname) ||
          /\.(?:localhost|internal|local)$/i.test(url.hostname)) return null;
      return url;
    } catch (_) { return null; }
  }
  // Never navigate this privileged WebView. Keep URLs out of href, title, src
  // and the clipboard until the reader explicitly asks to copy an address.
  function review(value, load) {
    const dialog = el('dialog', 'zmd-dialog');
    const text = el('code', '', value);
    text.dir = 'ltr';
    const note = el('p', '', tr(load ? 'ipfs' : 'caution'));
    const cancel = button(tr('cancel'), '', () => dialog.close());
    const proceed = button(tr(load ? 'view' : 'copy'), 'zmd-accept', async () => {
      if (!dialog.open || proceed.disabled) return;
      proceed.disabled = true;
      try {
        if (load) {
          dialog.close();
          await load();
        } else {
          await navigator.clipboard.writeText(value);
          dialog.close();
        }
      } catch (_) {
        if (!load) {
          note.textContent = tr('manual');
          proceed.disabled = false;
          window.getSelection()?.selectAllChildren(text);
        }
      }
    });
    dialog.append(el('strong', '', tr(load ? 'view' : 'leave')), text, note, el('div', '', cancel, proceed));
    dialog.addEventListener('close', () => dialog.remove(), {once:true});
    document.body.append(dialog);
    dialog.showModal();
    cancel.focus();
  }

  // Lightweight local syntax highlighting for JS, Rust, Python and JSON.
  // Language names from the author are never used as class or element names.
  const keywords = new Set(('as async await break case catch class const continue def else enum export false False fn for from function if impl import in let match mut new None null pub raise return self static struct switch throw trait true True try type use var while yield').split(' '));
  function code(token) {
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
  function markdown(text, options) {
    // The current signed wire limit is 4,000 bytes (community) or 4,096
    // (mail). Bound lexer work, table expansion, nesting and resulting nodes.
    if (text.length > 4096 || bytes.encode(text).length > 4096 ||
        /[>*_~`\[\]()|\\]{64}/.test(text) ||
        text.split('\n').some(line => line.split('|').length > 32)) throw RangeError();
    const tokens = window.marked.lexer(text, {gfm:true, breaks:true});
    let budget = 1200;
    function spend(count = 1) {
      if ((budget -= count) < 0) throw RangeError();
    }
    function append(parent, nodes, depth = 0) {
      if (depth > 12) throw RangeError();
      for (const token of nodes) {
        spend();
        const add = (tag, children = token.tokens) => {
          const child = el(tag);
          append(child, children, depth + 1);
          parent.append(child);
          return child;
        };
        switch (token.type) {
          case 'space': break;
          case 'heading': add(['p','h1','h2','h3','h4','h5','h6'][token.depth] || 'p'); break;
          case 'paragraph': add('p'); break;
          case 'blockquote': case 'strong': case 'em': case 'del': add(token.type); break;
          case 'hr': case 'br': parent.append(el(token.type)); break;
          case 'list': {
            const list = el(token.ordered ? 'ol' : 'ul');
            if (token.ordered && Number.isInteger(token.start)) list.start = token.start;
            for (const item of token.items) {
              spend();
              const li = el('li');
              append(li, item.tokens, depth + 1);
              list.append(li);
            }
            parent.append(list);
            break;
          }
          case 'table': {
            const table = el('table');
            const row = (cells, tag) => {
              spend(cells.length + 1);
              const line = el('tr');
              for (const cell of cells) {
                const item = el(tag);
                append(item, cell.tokens, depth + 1);
                line.append(item);
              }
              return line;
            };
            const body = el('tbody');
            table.append(el('thead', '', row(token.header, 'th')), body);
            for (const cells of token.rows) body.append(row(cells, 'td'));
            parent.append(el('div', 'zmd-table', table));
            break;
          }
          case 'codespan': parent.append(el('code', '', token.text)); break;
          case 'code': parent.append(code(token)); break;
          case 'link': {
            const url = external(token.href);
            if (!url) { parent.append(token.raw); break; }
            const link = button(token.text || url.hostname, 'zmd-link', () => review(url.href));
            link.append(el('span', '', ' ↗ ' + url.hostname));
            parent.append(link);
            break;
          }
          case 'image': {
            // Only the public community has a user-approved CID loader.
            // Never turn arbitrary image links into remote requests.
            const cid = /^ipfs:\/\/(bafkrei[a-h][a-z2-7]{50}[aeimquy4])$/.exec(token.href)?.[1];
            if (!cid || options.private !== false || !options.onImage) {
              parent.append(token.raw);
              break;
            }
            const thumb = button(tr('view') + (token.text ? ' · ' + token.text : ''), 'zmd-link',
              () => review(cid, async () => {
                if (!thumb.isConnected) return;
                try { await options.onImage(cid); } catch (_) { thumb.textContent = tr('failed'); }
              }));
            parent.append(thumb);
            break;
          }
          case 'text':
            if (token.tokens) append(parent, token.tokens, depth + 1);
            else if (options.tag) {
              for (const bit of token.text.split(/(#[\p{L}\p{N}_-]+)/gu)) {
                spend();
                parent.append(bit.startsWith('#') && bit.length > 1 ? options.tag(bit) : bit);
              }
            } else parent.append(token.text);
            break;
          case 'escape': parent.append(token.text); break;
          case 'checkbox': parent.append(token.checked ? '☑ ' : '☐ '); break;
          case 'html': default: parent.append(token.raw || ''); break;
        }
      }
    }
    const result = el('div', 'zmd-content');
    append(result, tokens);
    return result;
  }
  function render(wire, options = {}) {
    if (typeof wire === 'string' && wire.startsWith('ZATT1\n')) {
      const record = window.ZAttachments?.read(wire);
      if (!record) return el('div', 'zmd-muted', 'ZATT1 · ×');
      const body = render(record.text, options);
      if (!options.preview) body.append(record.view(options));
      return body;
    }
    const text = safe(plain(wire));
    if (!formatted(wire)) return el('div', 'zmd-plain', text);
    try {
      const result = markdown(text, options);
      if (!options.preview) result.append(el('details', 'zmd-source',
        el('summary', '', tr('source')), el('pre', '', text)));
      return result;
    } catch (_) {
      return el('div', 'zmd-plain', el('div', 'zmd-muted', tr('size')), text);
    }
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
  window.addEventListener('pagehide', closeDialogs);
  window.addEventListener('zecmail-session-unavailable', closeDialogs);
  window.ZMarkdown = Object.freeze({editor, encode, plain, render, formatted});
})();
