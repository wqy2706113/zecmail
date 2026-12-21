/* Static, local line art for the fourteen Z levels. Geometry is in a 96-unit
   square. Thin ornaments drop away at list size to preserve the silhouette. */
(function (root) {
  'use strict';
  const names = [
    ['Electron', '电子', '전자'], ['Proton', '质子', '양성자'],
    ['Atomic nucleus', '原子核', '원자핵'], ['Atom', '原子', '원자'],
    ['Molecule', '分子', '분자'], ['Cell', '细胞', '세포'],
    ['Human body', '人体', '인체'], ['Earth', '地球', '지구'],
    ['Sun', '太阳', '태양'], ['Solar System', '太阳系', '태양계'],
    ['Milky Way', '银河系', '은하수'], ['Local Group', '本星系群', '국부 은하군'],
    ['Cosmic web', '宇宙网', '우주 거대 그물'], ['Observable universe', '可观测宇宙', '관측 가능한 우주']
  ];
  let serial = 0;
  const ivory = '#fff5cd', honey = '#ffd078', copper = '#bf7d34', ink = '#24170f';
  function add(parent, name, attrs) {
    const node = document.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    parent?.append(node);
    return node;
  }
  function icon(level, size = 32) {
    if (!Number.isInteger(level) || level < 1 || level > names.length) throw new RangeError('Unknown Z level');
    const n = Number.isFinite(size) ? Math.max(1, Math.min(512, Math.round(size))) : 32;
    const small = n <= 42, fine = small ? 2.4 : 1.15, weight = small ? 4.2 : 2.15;
    const lang = root.ZecI18n?.locale?.() || document.documentElement.lang;
    const title = names[level-1][lang.startsWith('zh') ? 1 : lang.startsWith('ko') ? 2 : 0];
    const svg = add(null, 'svg', {
      class: 'z-symbol z-level-' + level, viewBox:'0 0 96 96', width:n, height:n,
      role:'img', 'aria-label':title, focusable:'false', xmlns:'http://www.w3.org/2000/svg'
    });
    // The host's generic toolbar rule fixes SVGs at 20 px. CSSOM dimensions
    // override that rule without requiring inline style tags or a CSP change.
    svg.style.width = svg.style.height = n + 'px';
    add(svg, 'title', {}).textContent = title;
    const defs = add(svg, 'defs', {});
    const prefix = 'zsymbol-' + (++serial) + '-';
    function gradient(key, attrs, stops) {
      const id = prefix + key;
      const g = add(defs, 'cx' in attrs ? 'radialGradient' : 'linearGradient', {id, ...attrs});
      for (const [offset, color, alpha = 1] of stops)
        add(g, 'stop', {offset, 'stop-color':color, 'stop-opacity':alpha});
      return 'url(#' + id + ')';
    }
    const metal = gradient('metal', {x1:0,y1:0,x2:0.72,y2:1},
      [[0,ivory],[.37,'#ffe0a2'],[.74,'#ea9b40'],[1,'#ffce77']]);
    const sun = gradient('sun', {cx:.32,cy:.24,r:.82},
      [[0,'#fffad9'],[.33,'#ffda80'],[.72,'#f2a445'],[1,'#ac5921']]);
    const shade = gradient('shade', {cx:.34,cy:.1,r:.88},
      [[0,'#915622'],[.55,'#4c2c17'],[1,'#21170f']]);
    const glow = gradient('light', {cx:.5,cy:.5,r:.5},
      [[0,'#ffd975',.64],[.4,'#ffb22e',.2],[1,'#ff9a2b',0]]);
    const body = add(svg, 'g', {fill:'none',stroke:'none','stroke-linecap':'round','stroke-linejoin':'round'});
    function group(transform, parent = body) { return add(parent, 'g', {transform}); }
    function circle(cx,cy,r,fill = metal,stroke = 'none',width = fine,parent = body) {
      return add(parent,'circle',{cx,cy,r,fill,stroke,'stroke-width':width});
    }
    function path(d,stroke = metal,width = weight,fill = 'none',parent = body) {
      return add(parent,'path',{d,fill,stroke,'stroke-width':width});
    }
    function orbit(cx,cy,rx,ry,angle,stroke = metal,width = fine,parent = body) {
      return add(parent,'ellipse',{cx,cy,rx,ry,stroke,'stroke-width':width,transform:'rotate('+angle+' '+cx+' '+cy+')'});
    }
    function spark(x,y,r,parent = body) {
      const g = group('translate('+x+' '+y+') scale('+r/10+')',parent);
      circle(0,0,18,glow,'none',0,g);
      path('M0-10Q1-1 9 0Q1 1 0 10Q-1 1-9 0Q-1-1 0-10Z','none',0,ivory,g);
    }
    function bead(x,y,r,dark = false,parent = body) {
      circle(x,y,r+1.4,ink,'none',0,parent);
      circle(x,y,r,dark ? shade : sun,dark ? honey : '#ffe0a0',small ? 1.8 : 1,parent);
      if (r >= 8 && !small) {
        const g = group('translate('+x+' '+y+') scale('+r/10+')',parent);
        path('M-6-3Q-4-7 0-7',ivory,1.1,'none',g);
      }
    }
    function specks(points, parent = body) {
      if (small) return;
      for (const [x,y,r = 1] of points) circle(x,y,r,ivory,'none',0,parent);
    }
    function radial(count, paint) {
      for (let i=0; i<count; i++) paint(group('rotate('+ i*360/count +' 48 48)'), i);
    }
    function galaxy(x,y,k,angle,minor) {
      const g = group('translate('+x+' '+y+') rotate('+angle+') scale('+k+' '+k*.72+')');
      circle(0,0,42,glow,'none',0,g);
      const heavy = minor ? (small ? 10 : 5.5) : small ? 5.8 : 3.5;
      for (const rotation of [0,180]) {
        const arm = group('rotate('+rotation+')',g);
        path('M-3 3C-9-7 5-17 21-14C48-9 45 22 15 31C8 33 0 34-8 33',metal,heavy,'none',arm);
        if (!small || !minor)
          path('M7-1C20-9 34 2 28 13C24 21 16 24 7 25',honey,heavy*.5,'none',arm);
        if (!minor) {
          specks([[29,-18],[33,-16,1.4],[38,-13],[41,-8],[43,-2,.8],[32,19,1.2],[27,22],[20,25,.8],[7,19],[3,20,.7]], arm);
          if (!small) path('M-1-19Q21-29 36-15M43 12Q40 27 16 37',copper,1,'none',arm);
        }
      }
      circle(0,0,minor ? 10 : 7,ivory,'none',0,g);
    }

    circle(48,48,45,glow).setAttribute('opacity',small ? .52 : .36);
    switch (level) {
      case 1: { // The bright trace sweeps behind a negatively charged particle.
        const trail = group('rotate(-31 48 48)');
        orbit(48,48,43,16,0,metal,small ? 3.8 : 2,trail);
        if (!small) path('M9 37C20 22 72 21 86 37M77 65Q61 72 34 70',copper,1,'none',trail);
        bead(48,48,small ? 20 : 18);
        path('M39 48H57', ink,small ? 6 : 4.6);
        spark(80,20,small ? 7 : 5);
        specks([[24,24],[29,16,1.3],[67,76],[72,72,1.4],[15,44]]);
        break;
      }
      case 2:
        radial(3, g => {
          path('M20 23A37 37 0 0 1 69 17', metal,weight,'none',g);
          circle(72,20,small ? 3.7 : 2.8,honey,'none',0,g);
          if (!small) path('M21 17A41 41 0 0 1 52 7', copper,1,'none',g);
        });
        bead(48,48,26);
        path('M36 48H60M48 36V60', ink,small ? 6 : 5);
        break;
      case 3:
        if (!small) {
          radial(6, g => path('M48 5V10',honey,1.6,'none',g));
          circle(48,48,39,'none',copper,1).setAttribute('stroke-dasharray','1 6');
        }
        for (const [x,y,d] of [[48,24,0],[69,36,1],[69,60,0],[48,72,1],[27,60,0],[27,36,1],[48,48,0]])
          bead(x,y,13,!!d);
        break;
      case 4:
        for (const a of [0,60,-60]) orbit(48,48,42,16,a,metal,small ? 3.2 : 1.8);
        circle(48,48,22,glow);
        bead(48,48,small ? 8.5 : 7);
        for (const [x,y] of [[6,48],[69,12],[69,84]]) bead(x,y,small ? 4.3 : 3.4);
        break;
      case 5:
        path('M16 55L43 43L62 17M43 43L77 56M43 43L41 77',honey,small ? 6.5 : 4.8);
        if (!small) path('M16 55L43 43L62 17M43 43L77 56M43 43L41 77',ink,1.55);
        bead(16,55,9,true); bead(62,17,10); bead(77,56,11,true);
        bead(41,77,9); bead(43,43,15);
        specks([[20,27],[27,19,1.5],[70,74],[75,70,1.2]]);
        break;
      case 6: {
        const skin = 'M48 10C63 11 69 22 76 29C88 41 87 57 80 66C73 75 64 79 53 83C40 89 31 82 22 76C9 68 7 56 13 42C19 29 17 24 26 17Q36 9 48 10Z';
        path(skin,metal,weight,shade);
        if (!small) path(skin,honey,1,'none',group('translate(5 5) scale(.896)'));
        bead(42,46,15);
        circle(46,48,5,shade);
        path('M62 33Q70 37 69 45M30 65Q36 71 44 68',honey,small ? 5.5 : 5);
        if (!small) path('M62 33Q70 37 69 45M30 65Q36 71 44 68',ink,1.5);
        circle(62,61,small ? 4 : 3,ivory); circle(40,24,small ? 3 : 2,honey);
        specks([[52,24,1.3],[30,30],[22,54,1.6],[54,69],[72,54],[49,65,.9],[60,48,1.6]]);
        break;
      }
      case 7:
        circle(48,48,38,'none',metal,small ? 2.6 : 1.45);
        if (!small) {
          radial(12, g => path('M48 6V12',honey,1,'none',g));
          path('M19 48H77M48 14V78',copper,.9).setAttribute('stroke-dasharray','1 3');
        }
        circle(48,25,7,sun);
        path('M15 31Q14 28 18 29L39 34Q48 36 57 34L78 29Q82 28 81 31L58 42L55 54L65 76Q65 80 61 79L48 60L35 79Q31 80 31 76L41 54L38 42Z',
          metal,small ? 2 : 1,metal);
        circle(48,43,small ? 2 : 1.65,ink);
        break;
      case 8: {
        circle(48,48,36,shade,metal,weight);
        if (!small) {
          orbit(48,48,17,36,0,copper,.95);
          path('M12 48H84M20 26Q48 38 76 26M20 70Q48 58 76 70',copper,.95);
        }
        path('M18 30L27 20L38 15L51 13L46 21L39 22L37 28L44 31L38 37L33 35L27 42L28 48L35 49L38 54L46 57L45 63L39 68L35 78L32 71L32 62L27 57L28 51L20 44L16 43Z', 'none',0,metal);
        path('M62 18L72 23L79 32L80 37L70 39L65 35L59 39L64 43L73 44L79 50L72 58L70 66L63 72L60 62L60 55L53 54L51 47L56 42L52 36L58 31L54 26Z','none',0,metal);
        circle(46,26,small ? 2.6 : 1.8,ivory);
        if (!small) path('M10 36A40 40 0 0 1 57 9M86 59A40 40 0 0 1 49 88',honey,1);
        break;
      }
      case 9:
        radial(small ? 12 : 16, (g,i) => {
          path(i%2 ? 'M48 11L50 18H46Z' : 'M48 3L51 18H45Z','none',0,metal,g);
          if (!small) circle(54,15,1,ivory,'none',0,g);
        });
        circle(48,48,25,sun,ivory,1.65);
        if (!small) {
          path('M30 39Q38 23 56 29M37 66Q59 76 68 52',ivory,1.25);
          path('M34 42Q39 30 51 32',ivory,1.3);
          specks([[47,36],[59,59,1.65],[63,54]]);
        }
        break;
      case 10: {
        const plane = group('rotate(-35 48 48)');
        for (const r of [20,32,45]) orbit(48,48,r,r*.66,0,metal,small ? 2.9 : 1.55,plane);
        circle(48,48,22,glow);
        bead(48,48,small ? 9 : 8);
        bead(29,52,4,false,plane); bead(67,65,5.4,false,plane);
        bead(80,27,7,true,plane);
        if (!small) orbit(80,27,11,3,22,ivory,1.4,plane);
        bead(16,69,4.5,false,plane);
        specks([[24,22],[28,18,1.5],[79,73],[12,44]]);
        break;
      }
      case 11:
        galaxy(48,48,1.06,-28,false);
        spark(24,21,small ? 6 : 4.5); spark(76,72,4.5);
        specks([[34,19],[22,26],[15,30],[67,78,1.4],[66,10],[85,54],[46,9],[50,86]]);
        break;
      case 12:
        if (!small) path('M62 26L25 40L50 71Z',copper,1).setAttribute('stroke-dasharray','1.5 4');
        galaxy(62,26,.47,27,true); galaxy(25,40,.48,-37,true); galaxy(50,71,.51,-12,true);
        spark(21,69,5); spark(77,54,4); spark(32,14,3);
        specks([[58,48],[32,21,1.2],[19,61],[35,66],[70,71,1.4],[28,76],[84,34]]);
        break;
      case 13: {
        const net = 'M12 51L24 22L49 33L69 14L78 39L84 62L62 74L34 81L24 65ZM24 22L39 57L49 33L78 39L62 74L39 57L24 65M39 57L12 51M39 57L34 81M39 57L78 39M62 74L49 33';
        path(net,metal,small ? 2.7 : 1.25);
        if (!small) {
          path('M9 38L24 22L45 9L69 14M24 22L33 12M49 33L45 9M39 57L28 47L35 35L24 22M39 57L62 55L78 39M62 55L84 62M62 55L62 74M78 39L88 48M78 39L82 23M62 74L56 87M24 65L14 73M12 51L6 59',copper,.95);
          specks([[9,38],[45,9,2.3],[33,12],[28,47],[35,35,1.4],[62,55,2],[88,48],[56,87],[82,23],[14,73],[6,59]]);
        }
        for (const [x,y,r] of [[12,51,3],[24,22,4],[49,33,3.2],[69,14,2.4],[78,39,3.4],[84,62,2.8],[62,74,4],[34,81,2.6],[24,65,2.5],[39,57,5]]) {
          circle(x,y,r*3.5,glow); circle(x,y,r+(small ? .9 : 0),ivory);
        }
        break;
      }
      case 14:
        circle(48,48,37,'none',metal,small ? 3 : 1.9);
        circle(48,48,41,'none',honey,fine).setAttribute('stroke-dasharray',small ? '2 9' : '.6 4');
        for (const angle of [45,-45]) orbit(48,48,37,small ? 14 : 15,angle,metal,small ? 2.8 : 1.25);
        if (!small) {
          circle(48,48,26,'none',copper,.95);
          for (const angle of [0,90]) orbit(48,48,37,10,angle,copper,.9);
          radial(8, g => path('M48 4V10',ivory,1.3,'none',g));
          specks([[30,23],[73,30,1.5],[66,73],[23,66,1.5],[23,30],[66,23,1.4],[73,66],[30,73,1.4]]);
        }
        circle(48,48,27,glow);
        path('M48 18L52 42L78 48L52 54L48 78L44 54L18 48L44 42Z','none',0,sun);
        spark(48,48,small ? 17 : 13);
        break;
    }
    return svg;
  }
  root.ZSymbols = Object.freeze({icon});
})(window);
