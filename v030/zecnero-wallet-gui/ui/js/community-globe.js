/* A local illustration. There is no IP lookup or peer geolocation.
 * The globe and the orbits are artwork. Only the adjacent counters are data. */
window.communityGlobe = function (canvas) {
  'use strict';
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  // Generalized, hand-drawn outlines on the visible hemisphere.
  const shapes = [
    'M-17 15L-16 25 -9 29 -5 36 10 37 12 33 22 32 30 31 34 28 37 21 44 11 51 12 49 4 42 -2 40 -11 35 -18 36 -23 29 -33 20 -35 13 -26 11 -17 12 -6 9 2 5 5 -3 5 -7 4 -14 9Z',
    'M-9 37L-10 44 0 44 -5 49 9 54 12 57 17 54 26 60 31 60 30 65 38 67 42 64 49 69 59 69 66 73 72 70 76 73 93 77 112 75 114 72 130 72 135 69 151 71 162 68 179 67 172 62 158 60 162 56 156 51 155 57 145 59 138 54 141 48 137 44 129 42 130 36 126 34 125 40 121 39 118 35 122 31 120 25 111 21 107 21 106 17 109 12 105 8 103 12 100 13 101 6 104 2 103 1 98 8 98 16 94 16 90 22 85 20 81 15 78 8 76 9 72 19 68 23 60 25 54 26 48 30 51 25 55 25 57 22 60 22 57 18 52 16 44 13 40 18 34 29 36 36 29 36 26 39 28 42 34 42 36 45 40 45 36 47 29 46 27 41 23 40 24 36 20 39 14 45 12 44 17 40 15 38 9 44 3 43 -1 38Z',
    'M5 58L6 62 14 68 24 71 30 70 24 66 22 61 17 63 14 57 11 55 11 60Z',
    'M-6 50L-2 54 -5 57 -3 59 1 55 2 51Z M-10 51L-9 55 -6 55 -6 52Z',
    'M115 -34L114 -22 123 -15 129 -15 132 -12 137 -16 142 -10 145 -17 153 -28 149 -37 141 -39 135 -33 128 -31 122 -34Z',
    'M95 6L104 1 107 -6 103 -5Z M106 -6L115 -7 114 -9 109 -8Z M109 0L112 4 118 7 119 2 116 -4 110 -3Z M120 18L124 15 122 12 125 8 123 6 120 11Z',
    'M131 32L138 36 141 41 142 37 136 33Z M140 44L144 46 145 43 142 42Z M46 -25L44 -23 45 -17 50 -13 49 -21Z M80 9L82 7 81 5 79 6Z M121 25L122 23 120 21Z'
  ].map(path => new Path2D(path));
  const rad = Math.PI / 180;
  const dots = [];
  const focus = 0.44, turn = -0.2;
  function point(lon, lat) {
    const a = (lon - 61) * rad, b = lat * rad;
    const x = Math.sin(a) * Math.cos(b);
    const z = Math.cos(a) * Math.cos(b);
    const y = z * Math.sin(focus) - Math.sin(b) * Math.cos(focus);
    const front = z * Math.cos(focus) + Math.sin(b) * Math.sin(focus);
    return [x * Math.cos(turn) - y * Math.sin(turn), x * Math.sin(turn) + y * Math.cos(turn), front];
  }
  let seed = 206;
  const random = () => (seed = Math.imul(seed, 1664525) + 1013904223 >>> 0) / 4294967296;
  for (let y = -82; y < 88; y += 1.42) {
    const step = 1.42 / Math.cos(y * rad);
    for (let x = -90; x < 200; x += step) {
      const [u, v, z] = point(x, y);
      if (z < .07) continue;
      const land = shapes.some(p => ctx.isPointInPath(p, x, y));
      const weight = random();
      if (land || weight < .33) dots.push([u, v, z, land, weight]);
    }
  }
  const routes = [
    [15, 48, 77, 29, .28], [77, 29, 120, 37, .26], [120, 37, 104, 2, .22],
    [15, 48, 104, 2, .24], [32, 1, 77, 29, .16], [32, 1, 15, 48, .18],
    [55, 25, 115, 53, .44], [115, 53, 14, 48, .34], [104, 2, 55, 25, .25],
    [15, 48, -28, 34, .24], [120, 37, 151, 54, .23]
  ].map(([a,b,c,d,h]) => {
    const [x,y] = point(a,b), [u,v] = point(c,d);
    return [x,y,(x+u)/2,(y+v)/2-h,u,v];
  });
  const base = document.createElement('canvas');
  const reduce = matchMedia('(prefers-reduced-motion: reduce)');
  let frame, visible = false, last = 0;
  function paint() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const W = Math.round(canvas.clientWidth*dpr), H = Math.round(canvas.clientHeight*dpr);
    if (!W || !H) return;
    canvas.width = base.width = W;
    canvas.height = base.height = H;
    const g = base.getContext('2d');
    const r = Math.min(W*.345, H*.77);
    const ox = W*.596, oy = H*.82;
    const ink = (x,y,sz,color) => { g.beginPath(); g.arc(x,y,sz,0,Math.PI*2); g.fillStyle=color; g.fill(); };
    const light = (x,y,r,stops) => {
      const grad = g.createRadialGradient(x,y,0,x,y,r);
      stops.forEach(([p,c]) => grad.addColorStop(p,c));
      ink(x,y,r,grad);
    };
    const line = (x,y,u,v,colour) => {
      g.strokeStyle = colour; g.lineWidth=.5*dpr; g.beginPath(); g.moveTo(x,y); g.lineTo(u,v); g.stroke();
    };
    for (let i=0; i<18; i++) line(W-i*24*dpr,0,W-i*24*dpr,H,'#f9843911');
    for (let i=0; i<8; i++) line(0,H-i*24*dpr,W,H-i*24*dpr,'#f9843911');
    for (let i=0;i<90;i++) ink(random()*W,random()*H,random()*.75*dpr,'#ff9e5088');
    g.translate(ox,oy); g.scale(r,r);
    light(0,0,1.35,[[0,'#1f140d'],[.69,'#532309'],[.74,'#fd600538'],[.88,'#f6731510'],[1,'#f7690500']]);
    const orbit = (rx,ry,a,c) => {
      g.strokeStyle=c; g.lineWidth=.5*dpr/r; g.beginPath(); g.ellipse(0,0,rx,ry,a,0,Math.PI*2); g.stroke();
    };
    orbit(1.55,.53,-.43,'#ff933f77');
    orbit(1.38,.72,.34,'#fa833440');
    orbit(1.7,.22,-.17,'#f576222e');
    light(0,0,1,[[0,'#160e0b'],[.68,'#24120b'],[.91,'#341808'],[.99,'#6c290d'],[1,'#ed6d25']]);
    g.save(); g.beginPath(); g.arc(0,0,1,0,Math.PI*2); g.clip();
    for (let i=-75; i<=180; i+=15) {
      for (let j=0;j<2;j++) {
        if (j && i>75) continue;
        g.beginPath(); let pen=false;
        for(let k=-145;k<=252;k+=3) {
          const [x,y,z]=j?point(k,i):point(i,k);
          if (z<0 || (!j && Math.abs(k)>90)) {pen=false;continue;}
          if (pen) g.lineTo(x,y); else g.moveTo(x,y);
          pen=true;
        }
        g.strokeStyle='#f58e462f';g.lineWidth=.45*dpr/r;g.stroke();
      }
    }
    for (const [x,y,z,land,k] of dots) {
      g.globalAlpha=land ? .48+.52*k : .27;
      ink(x,y,(land ? .0069:.004)*(.45+.55*Math.sqrt(z)),land ? (k>.88?'#ffba73':'#ff8229'):'#f9732f');
    }
    g.globalAlpha=1; g.restore();
    for(const [x,y,cx,cy,u,v] of routes) {
      g.beginPath();g.moveTo(x,y);g.quadraticCurveTo(cx,cy,u,v);
      g.lineWidth=.65*dpr/r;g.strokeStyle='#ffad6a9e';g.stroke();
      light(x,y,.116,[[0,'#ffce89'],[.22,'#ff7b16a3'],[1,'#ff540000']]);
      ink(x,y,.017,'#fff0ce');
    }
    g.setTransform(1,0,0,1,0,0);
    const shade=g.createLinearGradient(0,0,0,H);
    shade.addColorStop(.46,'#100f0e00');shade.addColorStop(1,'#130f0dad');
    g.fillStyle=shade;g.fillRect(0,0,W,H);
    ctx.setTransform(r,0,0,r,ox,oy);
    draw(0);
  }
  function draw(now) {
    ctx.save(); ctx.resetTransform(); ctx.clearRect(0,0,canvas.width,canvas.height);
    ctx.drawImage(base,0,0);ctx.restore();
    if (reduce.matches) return;
    ctx.shadowColor='#ff7621';ctx.shadowBlur=6;
    routes.forEach(([x,y,cx,cy,u,v],i)=>{
      const s=(now/(4200+i*270)+i*.37)%1;
      for(let n=0;n<8;n++) {
        const t=Math.max(0,s-n*.008), q=1-t;
        ctx.globalAlpha=(1-n/8)*Math.min(1,t*6,q*6);
        ctx.fillStyle=n?'#ff962f':'#ffeeb8';ctx.beginPath();
        ctx.arc(q*q*x+2*q*t*cx+t*t*u,q*q*y+2*q*t*cy+t*t*v,n?.008:.013,0,Math.PI*2);
        ctx.fill();
      }
    });
    ctx.globalAlpha=1;ctx.shadowBlur=0;
  }
  function loop(time) {
    if(time-last>65) {draw(time);last=time;}
    frame=requestAnimationFrame(loop);
  }
  function update() {
    cancelAnimationFrame(frame);
    if (visible && !document.hidden && !reduce.matches && canvas.closest('[data-stage="synced"],[data-stage="syncing"],[data-stage="history"]')) {
      frame=requestAnimationFrame(loop);
    } else if (base.width) draw(0);
  }
  const resize=new ResizeObserver(paint);
  const inView=new IntersectionObserver(entries=>{visible=entries[0].isIntersecting;update();});
  const phase=new MutationObserver(update);
  phase.observe(canvas.parentNode,{attributes:true,attributeFilter:['data-stage']});
  resize.observe(canvas);inView.observe(canvas);
  reduce.addEventListener('change',update);document.addEventListener('visibilitychange',update);
  window.addEventListener('pagehide',()=>{
    cancelAnimationFrame(frame);resize.disconnect();inView.disconnect();phase.disconnect();
    reduce.removeEventListener('change',update);document.removeEventListener('visibilitychange',update);
  },{once:true});
};
