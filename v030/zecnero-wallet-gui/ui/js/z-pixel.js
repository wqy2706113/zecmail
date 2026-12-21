/* Z portrait V1. Row-major 32 by 32, upper nibble first. The immutable palette
   is part of the format, not an extra 16 colours sent alongside each image. */
(function (root) {
  'use strict';
  const N = 32, MAX = N * N, BLANK = '0'.repeat(MAX);
  const palette = Object.freeze([
    '#10121f', '#272a46', '#464785', '#8175c8', '#f2f2ed', '#e3b88a', '#ffdf74', '#ffa631',
    '#dd5b27', '#903449', '#ff6974', '#f2acd4', '#93efdf', '#22bdb2', '#287b91', '#427fed'
  ]);
  const rgb = palette.map(color => color.slice(1).match(/../g).map(c => parseInt(c, 16)));
  const valid = hex => typeof hex === 'string' && hex.length === MAX && /^[0-9a-f]+$/.test(hex);
  const encode = pixels => Array.from(pixels, p => p.toString(16)).join('');
  const decode = hex => {
    if (!valid(hex)) throw new RangeError('Invalid portrait');
    return Uint8Array.from(hex, c => parseInt(c, 16));
  };
  const index = (x, y) => y * N + x;
  function line(x, y, u, v, draw) {
    const n = Math.max(Math.abs(u - x), Math.abs(v - y), 1);
    for (let i = 0; i <= n; i++) draw(Math.round(x + (u - x) * i / n), Math.round(y + (v - y) * i / n));
  }
  function fill(pixels, x, y, ink) {
    const first = index(x, y), color = pixels[first];
    if (color === ink) return;
    const pending = [first];
    pixels[first] = ink;
    const add = i => {
      if (pixels[i] === color) {
        pixels[i] = ink;
        pending.push(i);
      }
    };
    while (pending.length) {
      const i = pending.pop();
      if (i % N) add(i - 1);
      if (i % N < N - 1) add(i + 1);
      if (i >= N) add(i - N);
      if (i < MAX - N) add(i + N);
    }
  }
  function quantize(bytes) {
    const pixels = new Uint8Array(MAX);
    for (let i = 0; i < MAX; i++) {
      const k = i * 4, alpha = bytes[k + 3] / 255;
      const r = bytes[k] * alpha + rgb[0][0] * (1 - alpha);
      const g = bytes[k + 1] * alpha + rgb[0][1] * (1 - alpha);
      const b = bytes[k + 2] * alpha + rgb[0][2] * (1 - alpha);
      let best = Infinity;
      rgb.forEach(([red, green, blue], j) => {
        const distance = 3 * (r - red) ** 2 + 5 * (g - green) ** 2 + 2 * (b - blue) ** 2;
        if (distance < best) {
          best = distance;
          pixels[i] = j;
        }
      });
    }
    return pixels;
  }
  // Read only a local still PNG/JPEG with a bounded raster. Reject SVG, unknown
  // encodings and oversized dimensions before handing data to the image decoder.
  const fits = (w, h) => w > 0 && h > 0 && w <= 4096 && h <= 4096 && w * h <= 12000000;
  function raster(bytes, type) {
    const data = new DataView(bytes);
    if (bytes.byteLength < 24) return false;
    if (type === 'image/png') {
      return data.getUint32(0) === 0x89504e47 && data.getUint32(4) === 0x0d0a1a0a &&
        data.getUint32(8) === 13 && data.getUint32(12) === 0x49484452 &&
        fits(data.getUint32(16), data.getUint32(20));
    }
    if (type !== 'image/jpeg' || data.getUint16(0) !== 0xffd8) return false;
    for (let i = 2; i + 4 <= bytes.byteLength;) {
      if (data.getUint8(i++) !== 0xff) return false;
      while (i < bytes.byteLength && data.getUint8(i) === 0xff) i++;
      if (i + 3 > bytes.byteLength) return false;
      const marker = data.getUint8(i++), size = data.getUint16(i);
      if (size < 2 || i + size > bytes.byteLength || marker === 0xda || marker === 0xd9) return false;
      if ([0xc0, 0xc1, 0xc2].includes(marker))
        return size >= 8 && fits(data.getUint16(i + 5), data.getUint16(i + 3));
      i += size;
    }
    return false;
  }

  // Small original sprites built directly in the same indexed format as user art.
  function template(draw) {
    const a = new Uint8Array(MAX);
    const dot = (x, y, v) => {
      if (x >= 0 && x < N && y >= 0 && y < N) a[index(x, y)] = v;
    };
    function rect(x, y, w, h, v) {
      for (let i = 0; i < w; i++) for (let j = 0; j < h; j++) dot(x + i, y + j, v);
    }
    function disk(x, y, radius, v) {
      for (let i = -radius; i <= radius; i++) for (let j = -radius; j <= radius; j++)
        if (i*i + j*j <= radius*radius + radius / 2) dot(x + i, y + j, v);
    }
    function star(x, y, v) {
      rect(x - 1, y, 3, 1, v);
      rect(x, y - 1, 1, 3, v);
      dot(x, y, 4);
    }
    function reflect(rows, start) {
      rows.forEach((row, y) => Array.from(row).forEach((hex, x) => {
        if (hex === '.') return;
        dot(x, y + start, parseInt(hex, 16));
        dot(31 - x, y + start, parseInt(hex, 16));
      }));
    }
    draw({ dot, rect, disk, star, reflect });
    return encode(a);
  }
  const templates = Object.freeze([
    template(({ dot, disk, star, reflect }) => {
      disk(16, 16, 14, 1);
      star(16, 4, 6); star(3, 21, 7); star(28, 9, 6);
      for (const [x,y] of [[9,3],[26,25],[2,11],[21,5],[5,25],[23,28]]) dot(x,y,3);
      reflect([
        '....77..........', '....767.........', '....7677........', '....70477.......',
        '....705477..7777', '....705547776666', '....807557777777', '....807777777777',
        '.....87776677778', '.....87777777778', '....877700007778', '....874480600777',
        '...8744440008877', '..85444444458887', '...8544444444444', '....854444444000',
        '......5544444400', '........55444440', '.........0855555', '........0dcee888',
        '........0edddccc', '.........00eeedd', '............00ee', '..............00'
      ], 4);
    }),
    template(({ star, dot, rect }) => {
      star(7, 5, 3); star(25, 24, 6); star(4, 15, 4);
      for (const [x,y] of [[3,9],[14,4],[24,6],[28,19],[16,28],[7,25]]) dot(x,y,12);
      for (let i = 1; i < 31; i++) {
        const y = 16 - (i - 16) * .46;
        const r = Math.sqrt(Math.max(0, 1 - ((i - 16) / 15) ** 2));
        dot(i, Math.round(y - 4 * r), 8);
      }
      for (let y = -10; y <= 10; y++) for (let x = -10; x <= 10; x++) {
        if (x*x + y*y > 99) continue;
        const t = Math.round(y + x*.27 + Math.sin(x / 3) * .8);
        const color = t < -6 ? 6 : t < -4 ? 7 : t === -4 ? 6 : t < 1 ? 7 : t < 3 ? 8 : t === 3 ? 7 : 8;
        dot(x + 16, y + 16, (x + 3)**2 + (y + 3)**2 > 98 ? 9 : color);
      }
      for (let i = 1; i < 31; i++) {
        const y = 16 - (i - 16) * .46 + 4 * Math.sqrt(Math.max(0, 1 - ((i - 16) / 15) ** 2));
        rect(i, Math.round(y), 1, 3, 0);
        rect(i, Math.round(y), 1, 2, i < 6 || i > 26 ? 3 : 12);
      }
    }),
    template(({ star, dot, reflect }) => {
      star(4, 8, 12); star(28, 23, 6);
      for (const [x,y] of [[21,3],[8,23],[27,12],[23,29],[11,5],[4,17]]) dot(x,y,3);
      reflect([
        '..............77','..............66','...............2','...............3',
        '...........34444','.........3444444','........34444444','.......344433333',
        '.......344200000','......0342000000','....770342000cc0','....87034200cdc0',
        '....87034200dd00','....870342000000','....870342000000','.....20344200000',
        '.......344433333','........23344444','..........223333','............7777',
        '.........3444888','........34444442','.......342337777','.......342336767'
      ], 4);
    }),
    template(({ rect, disk, dot, star }) => {
      rect(0, 0, 32, 16, 1); rect(0, 10, 32, 9, 2); rect(0, 14, 32, 6, 3);
      star(10, 5, 3); dot(6, 10, 11); dot(27, 9, 6);
      disk(20, 13, 7, 6);
      for (let y = 12; y < 20; y++) for (let x = 13; x <= 27; x++)
        if ((x-20)**2 + (y-13)**2 <= 52) dot(x, y, y < 15 ? 7 : y === 16 ? 9 : 10);
      for (let x = 0; x < 32; x++) {
        const y = 10 + Math.round(Math.abs(x - 9) * .86);
        rect(x, y, 1, 21 - y, x > 9 ? 1 : 2);
        if (y < 14) rect(x, y, 1, 1 + (x % 2), x > 9 ? 3 : 4);
        const z = 14 + Math.round(Math.abs(x - 28) * .65);
        rect(x, z, 1, 22 - z, 0);
      }
      rect(0, 20, 32, 12, 1);
      for (let i = 0; i < 10; i++) {
        const w = 8 - Math.floor(i / 2);
        rect(19 - Math.floor(w/2) + i%3, i + 20, w, 1, [7,10,9,10,3,9,3,2,3,2][i]);
        rect(i%2 ? 4+i : 24+i%3, i + 20, 4, 1, 2);
      }
      for (let i = 0; i <= 11; i++) {
        rect(i, 25+Math.floor(i*.5), 1, 7, 0);
        rect(31-i, 24+Math.floor(i*.7), 1, 8, 0);
      }
    }),
    template(({ rect, disk, star, dot }) => {
      disk(16, 16, 13, 1); star(8, 7, 6); star(25, 18, 7);
      rect(15, 10, 2, 11, 13);
      for (let i = 0; i < 8; i++) {
        const width = Math.min(3, i, 7 - i);
        rect(16+i, 12-i-width, 1, width*2+1, 14);
        rect(16+i, 12-i-width, 1, width+1, i > 3 ? 12 : 13);
        rect(15-i, 17-i-width, 1, width*2+1, 14);
        rect(15-i, 17-i-width, 1, width+1, i > 3 ? 12 : 13);
      }
      rect(9, 19, 14, 3, 8); rect(9, 19, 14, 2, 6); rect(10, 22, 12, 3, 7);
      rect(11, 25, 10, 2, 7); rect(11, 27, 10, 1, 8); rect(19, 22, 2, 5, 8);
      rect(13, 23, 1, 2, 0); rect(18, 23, 1, 2, 0); rect(15, 25, 2, 1, 8);
      dot(25, 13, 6); dot(5, 20, 12);
    })
  ]);

  function paint(canvas, pixels) {
    const ctx = canvas.getContext('2d');
    const size = canvas.width;
    const edge = i => Math.round(i * size / N);
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
      ctx.fillStyle = palette[pixels[index(x, y)]];
      ctx.fillRect(edge(x), edge(y), edge(x+1)-edge(x), edge(y+1)-edge(y));
    }
  }
  function avatar(hex, size = 40) {
    const canvas = document.createElement('canvas');
    canvas.className = 'zp-avatar';
    canvas.width = canvas.height = Number.isInteger(size) ? Math.min(512, Math.max(1, size)) : 40;
    canvas.setAttribute('aria-hidden', 'true');
    paint(canvas, decode(hex));
    return canvas;
  }

  const words = {
    'Pixel studio': ['像素画室', '픽셀 스튜디오'],
    'Portrait canvas': ['头像画布', '프로필 캔버스'],
    'Start with a template': ['从模板开始', '템플릿으로 시작'],
    'Ember fox': ['赤焰狐', '불꽃 여우'],
    'Orbit': ['星环', '행성 고리'],
    'Scout': ['探路者', '탐사 로봇'],
    'Afterglow': ['落日余晖', '노을'],
    'Sprout': ['新芽', '새싹'],
    'Live preview': ['实时预览', '실시간 미리보기'],
    'Palette': ['调色板', '팔레트'],
    'Brush': ['画笔', '브러시'],
    'Eraser': ['橡皮', '지우개'],
    'Fill': ['填充', '채우기'],
    'Pick color': ['取色', '색 추출'],
    'Mirror': ['左右镜像', '좌우 대칭'],
    'Grid': ['网格', '격자'],
    'Undo': ['撤销', '실행 취소'],
    'Redo': ['重做', '다시 실행'],
    'Clear': ['清空', '지우기'],
    'Import': ['导入图片', '이미지 가져오기'],
    'The square center of your PNG or JPEG is converted locally to 16 colors.': ['在本机居中裁剪 PNG 或 JPEG，转换成 16 色。', '기기에서 PNG 또는 JPEG의 가운데를 정사각형으로 잘라 16색으로 변환합니다.'],
    'Choose a PNG or JPEG up to 4 MB and 12 MP, with each side at most 4096 pixels.': ['请选择不超过 4 MB、1200 万像素、单边最长 4096 像素的 PNG 或 JPEG 图片。', '4MB, 1200만 화소 이하의 PNG 또는 JPEG를 선택하세요. 한 변은 최대 4096픽셀입니다.'],
    'Draw with the pointer. Use arrow keys to move and Space to draw.': ['拖动画笔绘制，也可用方向键移动、空格键落笔。', '드래그해서 그리거나 화살표로 이동한 후 스페이스를 눌러 그리세요.']
  };
  const t = key => {
    const lang = root.ZecI18n?.locale?.() || document.documentElement.lang;
    return words[key]?.[lang === 'zh-CN' ? 0 : lang.startsWith('ko') ? 1 : -1] || key;
  };
  const icons = {
    brush: 'M15 5l4 4M5 15 17 3q1-1 2 0l2 2q1 1 0 2L9 19l-6 2zM5 15l4 4',
    erase: 'M13 4q1-1 2 0l6 6q1 1 0 2l-8 8H9L3 14q-1-1 0-2zM7 8l10 9M12 20h9',
    fill: 'M4 3l8 8M10 4l8 8-8 8-8-8zM3 12h14M20 14q-4 6 0 6t0-6Z',
    pick: 'M14 6l4-4a3 3 0 0 1 4 4l-4 4M12 5l7 7M14 7 4 17l-1 4 4-1L17 10',
    undo: 'M9 4 3 10l6 6M4 10h10q7 0 7 7v2',
    redo: 'M15 4l6 6-6 6M20 10H10q-7 0-7 7v2',
    mirror: 'M12 2v3M12 8v3M12 14v3M12 20v2M8 5 2 17h6zM16 5l6 12h-6z',
    grid: 'M3 3h18v18H3zM9 3v18M15 3v18M3 9h18M3 15h18',
    import: 'M3 4h18v16H3zM3 17l6-7 5 6 3-3 4 4M15 8h1',
    clear: 'M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7M14 10v7'
  };
  const el = (tag, cls = '', ...children) => {
    const node = document.createElement(tag);
    node.className = cls;
    node.append(...children);
    return node;
  };
  function icon(name) {
    const ns = 'http://www.w3.org/2000/svg', svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', icons[name]);
    svg.append(path);
    return svg;
  }
  const instances = new WeakMap();
  function mount(container, { value, onChange } = {}) {
    instances.get(container)?.destroy();
    let pixels = decode(valid(value) ? value : templates[0]);
    let tool = 'brush', ink = 6, mirror = false, grid = true, active = null;
    let cursor = [15, 15], revision = 0, destroyed = false;
    const back = [], ahead = [], translations = [];
    const label = key => {
      const node = el('span');
      translations.push(() => { node.textContent = t(key); });
      return node;
    };
    const btn = (name, title, action, text = false) => {
      const b = el('button', 'zp-' + name);
      b.type = 'button';
      if (icons[name]) b.append(icon(name));
      if (text) b.append(label(title));
      b.addEventListener('click', action);
      translations.push(() => { b.setAttribute('aria-label', t(title)); b.title = t(title); });
      return b;
    };
    const pressed = (b, on) => b.setAttribute('aria-pressed', String(on));
    const editor = el('div', 'zp-editor');
    const canvas = avatar(encode(pixels), N), marker = el('canvas', 'zp-marker');
    marker.width = marker.height = 320;
    marker.setAttribute('aria-hidden', 'true');
    canvas.className = 'zp-plane';
    canvas.removeAttribute('aria-hidden');
    canvas.tabIndex = 0;
    canvas.setAttribute('role', 'application');
    translations.push(() => {
      canvas.setAttribute('aria-label', t('Portrait canvas'));
      canvas.setAttribute('aria-description', t('Draw with the pointer. Use arrow keys to move and Space to draw.'));
    });
    const surface = el('div', 'zp-surface', canvas, marker);
    const preview = avatar(encode(pixels), 64);
    const undo = btn('undo', 'Undo', () => history(back, ahead));
    const redo = btn('redo', 'Redo', () => history(ahead, back));
    const tools = [['brush','Brush'],['erase','Eraser'],['fill','Fill'],['pick','Pick color']].map(
      ([name, title]) => btn(name, title, () => { tool = name; sync(); }, true));
    const code = el('code', 'zp-color');
    const swatches = palette.map((c, i) => {
      const b = btn('swatch', c.toUpperCase(), () => select(i));
      const sample = el('canvas');
      sample.width = sample.height = 1;
      sample.setAttribute('aria-hidden', 'true');
      const ctx = sample.getContext('2d');
      ctx.fillStyle = c;
      ctx.fillRect(0, 0, 1, 1);
      b.append(sample);
      return b;
    });
    const symmetry = btn('mirror', 'Mirror', () => { mirror = !mirror; sync(); }, true);
    const tiles = btn('grid', 'Grid', () => { grid = !grid; sync(); }, true);
    const file = el('input', 'zp-file');
    file.type = 'file';
    file.accept = 'image/png,image/jpeg';
    file.hidden = true;
    const note = el('div', 'zp-note');
    note.setAttribute('role', 'alert');
    const load = btn('import', 'Import', () => file.click(), true);
    translations.push(() => { load.title = t('The square center of your PNG or JPEG is converted locally to 16 colors.'); });
    const empty = btn('clear', 'Clear', () => replace(decode(BLANK)), true);
    const art = templates.map((hex, i) => {
      const title = ['Ember fox','Orbit','Scout','Afterglow','Sprout'][i];
      const b = btn('template', title, () => replace(decode(hex)));
      b.append(avatar(hex, 64));
      return b;
    });
    const side = el('div', 'zp-side',
      el('div', 'zp-preview', preview, label('Live preview'), undo, redo),
      el('div', 'zp-tools', ...tools),
      el('div', 'zp-colors', el('div', 'zp-between', label('Palette'), code), el('div', 'zp-palette', ...swatches)),
      el('div', 'zp-options', symmetry, tiles, load, empty), file, note);
    editor.append(
      el('div', 'zp-between zp-heading', label('Pixel studio'), el('code', '', '32 × 32 · 512 B')),
      el('div', 'zp-layout', surface, side),
      el('div', 'zp-samples', label('Start with a template'), el('div', 'zp-templates', ...art)));
    function translate() { for (const fn of translations) fn(); }
    translate();
    container.replaceChildren(editor);
    root.addEventListener('zecmail-language-change', translate);
    function sync() {
      tools.forEach(b => pressed(b, b.classList.contains('zp-' + tool)));
      swatches.forEach((b, i) => pressed(b, i === ink));
      pressed(symmetry, mirror); pressed(tiles, grid);
      code.textContent = palette[ink].toUpperCase();
      surface.classList.toggle('zp-gridded', grid);
      surface.classList.toggle('zp-picking', tool === 'pick');
      const hex = encode(pixels);
      art.forEach((b, i) => pressed(b, templates[i] === hex));
      undo.disabled = !back.length;
      redo.disabled = !ahead.length;
      empty.disabled = hex === BLANK;
    }
    function select(i) {
      ink = i;
      if (tool === 'erase' || tool === 'pick') tool = 'brush';
      sync();
    }
    function redraw() {
      paint(canvas, pixels);
      paint(preview, pixels);
    }
    function changed() {
      revision++;
      note.textContent = '';
      sync();
      onChange?.(encode(pixels));
    }
    function commit(before) {
      if (pixels.every((p,i) => p === before[i])) return;
      back.push(before);
      if (back.length > 64) back.shift();
      ahead.length = 0;
      changed();
    }
    function finish() {
      if (!active) return;
      const gesture = active;
      active = null;
      if (canvas.hasPointerCapture(gesture.id)) canvas.releasePointerCapture(gesture.id);
      commit(gesture.before);
    }
    function history(from, to) {
      finish();
      if (!from.length) return;
      to.push(pixels);
      pixels = from.pop();
      redraw();
      changed();
    }
    function replace(next) {
      finish();
      const before = pixels;
      pixels = next;
      redraw();
      commit(before);
    }
    function outline(visible) {
      const ctx = marker.getContext('2d');
      ctx.clearRect(0, 0, 320, 320);
      if (!visible) return;
      const [x, y] = cursor;
      for (const u of mirror && tool !== 'pick' ? [x, 31-x] : [x]) {
        ctx.strokeStyle = '#10121f';
        ctx.lineWidth = 3;
        ctx.strokeRect(u*10 + .5, y*10 + .5, 9, 9);
        ctx.strokeStyle = '#ffffff';
        ctx.lineWidth = 1;
        ctx.strokeRect(u*10 + .5, y*10 + .5, 9, 9);
      }
    }
    const clamp = n => Math.max(0, Math.min(N - 1, n));
    function locate(e) {
      const r = canvas.getBoundingClientRect();
      cursor = [clamp(Math.floor(N * (e.clientX-r.left)/r.width)), clamp(Math.floor(N * (e.clientY-r.top)/r.height))];
      outline(true);
    }
    function stroke(previous) {
      const [x,y] = cursor;
      if (tool === 'pick') { select(pixels[index(x, y)]); return; }
      const color = tool === 'erase' ? 0 : ink;
      const put = (u,v) => {
        if (tool === 'fill') fill(pixels, u, v, color);
        else pixels[index(u,v)] = color;
      };
      line(...previous, x, y, (u,v) => { put(u, v); if (mirror) put(31-u, v); });
      redraw();
    }
    canvas.addEventListener('contextmenu', e => e.preventDefault());
    canvas.addEventListener('pointerdown', e => {
      if (active || !e.isPrimary || ![0,2].includes(e.button)) return;
      e.preventDefault();
      canvas.focus({preventScroll:true});
      locate(e);
      if (e.button === 2 || tool === 'pick') { select(pixels[index(...cursor)]); return; }
      revision++;
      const before = pixels.slice();
      stroke(cursor);
      if (tool === 'fill') { commit(before); return; }
      active = {id: e.pointerId, before, last: cursor};
      canvas.setPointerCapture(e.pointerId);
    });
    function move(e) {
      if (!e.isPrimary || (active && active.id !== e.pointerId)) return;
      locate(e);
      if (!active || (active.last[0] === cursor[0] && active.last[1] === cursor[1])) return;
      stroke(active.last);
      active.last = cursor;
    }
    canvas.addEventListener('pointermove', move);
    canvas.addEventListener('pointerup', e => {
      if (active?.id !== e.pointerId) return;
      move(e); finish();
    });
    for (const name of ['pointercancel','lostpointercapture'])
      canvas.addEventListener(name, e => { if (active?.id === e.pointerId) finish(); });
    canvas.addEventListener('pointerleave', () => outline(false));
    canvas.addEventListener('focus', () => outline(true));
    canvas.addEventListener('blur', () => outline(false));
    editor.addEventListener('keydown', e => {
      if (active || e.altKey) return;
      const keys = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'];
      if ((e.metaKey || e.ctrlKey) && ['z','y'].includes(e.key.toLowerCase())) {
        e.preventDefault();
        if (e.key.toLowerCase() === 'y' || e.shiftKey) history(ahead, back);
        else history(back, ahead);
      } else if (e.target === canvas && keys.includes(e.key)) {
        e.preventDefault();
        const i = keys.indexOf(e.key), axis = i < 2 ? 0 : 1;
        cursor[axis] = clamp(cursor[axis] + (i % 2 ? 1 : -1));
        outline(true);
      } else if (e.target === canvas && [' ', 'Enter'].includes(e.key)) {
        e.preventDefault();
        const before = pixels.slice();
        stroke(cursor); commit(before);
      }
    });
    file.addEventListener('change', async () => {
      const image = file.files[0];
      if (!image) return;
      file.value = '';
      const ticket = ++revision;
      let bitmap;
      try {
        if (image.size > 4 * 1024 * 1024 || !raster(await image.arrayBuffer(), image.type)) throw Error();
        if (destroyed || ticket !== revision) return;
        bitmap = await createImageBitmap(image);
        if (destroyed || ticket !== revision) return;
        if (!fits(bitmap.width, bitmap.height)) throw Error();
        const scratch = el('canvas');
        scratch.width = scratch.height = N;
        const ctx = scratch.getContext('2d');
        ctx.imageSmoothingQuality = 'high';
        const wh = Math.min(bitmap.width, bitmap.height);
        ctx.drawImage(bitmap, (bitmap.width-wh)/2, (bitmap.height-wh)/2, wh, wh, 0, 0, N, N);
        note.textContent = '';
        replace(quantize(ctx.getImageData(0, 0, N, N).data));
      } catch (_) {
        if (!destroyed && ticket === revision)
          note.textContent = t('Choose a PNG or JPEG up to 4 MB and 12 MP, with each side at most 4096 pixels.');
      } finally { bitmap?.close(); }
    });
    sync();
    const api = {
      value: () => encode(pixels),
      destroy() {
        if (destroyed) return;
        destroyed = true;
        active = null;
        root.removeEventListener('zecmail-language-change', translate);
        instances.delete(container);
        editor.remove();
      }
    };
    instances.set(container, api);
    return api;
  }
  const api = Object.freeze({ palette, valid, templates, avatar, mount });
  if (typeof module === 'object' && module.exports) module.exports = {
    ...api, encode, decode, line, fill, quantize, raster
  };
  else root.ZPixel = api;
})(typeof window !== 'undefined' ? window : globalThis);
