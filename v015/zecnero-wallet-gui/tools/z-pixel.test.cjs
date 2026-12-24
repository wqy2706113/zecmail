const test = require('node:test');
const assert = require('node:assert/strict');
const {resolve} = require('node:path');
const {readFileSync} = require('node:fs');
const P = require('../ui/js/z-pixel.js');

test('row-major packing keeps all 16 indices, 512 bytes and the high nibble first', () => {
  const pixels = Uint8Array.from({length:1024}, (_, i) => i % 16);
  const hex = P.encode(pixels);
  assert.equal(hex, '0123456789abcdef'.repeat(64));
  assert.equal(Buffer.from(hex, 'hex').length, 512);
  assert.deepEqual(P.decode(hex), pixels);
  assert.equal(new Set(P.palette).size, 16);
  assert.ok(P.palette.every(c => /^#[0-9a-f]{6}$/.test(c)));
  for (const bad of ['', null, true, 512, 'a'.repeat(1023), 'a'.repeat(1025), 'A'.repeat(1024),
    'g'.repeat(1024), '0'.repeat(1023)+'\n', {hex}]) {
    assert.equal(P.valid(bad), false);
    assert.throws(() => P.decode(bad), RangeError);
  }
});

test('all original templates are valid, editable and distinct', () => {
  assert.equal(new Set(P.templates).size, 5);
  for (const hex of P.templates) {
    const pixels = P.decode(hex);
    assert.ok(new Set(pixels).size >= 6);
    assert.ok(pixels.every(v => v <= 15));
    assert.equal(P.encode(pixels), hex);
  }
});

test('fill uses four neighbors and never wraps across opposite edges', () => {
  const p = new Uint8Array(1024);
  P.fill(p, 31, 31, 7);
  assert.ok(p.every(v => v === 7));
  p[31] = p[32] = p[33] = p[62] = 3;
  P.fill(p, 31, 0, 11);
  assert.deepEqual([p[31],p[32],p[33],p[62]], [11,3,3,3]);
  P.fill(p, 0, 1, 1);
  P.fill(p, 0, 1, 1);
  assert.equal(p[33], 1);
});

test('brush interpolation covers both endpoints in every direction', () => {
  for (const [x,y] of [[0,0],[1,30],[31,31],[15,0],[0,15],[15,15],[29,20]]) {
    const points = [];
    P.line(15,15,x,y,(u,v) => points.push([u,v]));
    assert.deepEqual(points[0], [15,15]);
    assert.deepEqual(points.at(-1), [x,y]);
    for (let i = 1; i < points.length; i++)
      assert.ok(points[i].every((n, j) => Math.abs(points[i-1][j] - n) <= 1));
  }
});

test('local quantizer round-trips the palette and composites transparency', () => {
  const data = new Uint8ClampedArray(4096);
  for (let i = 0; i < 16; i++) data.set(Buffer.from(P.palette[i].slice(1)+'ff','hex'), i*4);
  data.set([255,255,255,0], 16*4);
  assert.equal(P.encode(P.quantize(data)), '0123456789abcdef'+'0'.repeat(1008));
});

test('raster guard rejects disguised or oversized local imports', () => {
  const png = Uint8Array.from(Buffer.from('89504e470d0a1a0a0000000d494844520000040000000800','hex'));
  assert.equal(P.raster(png.buffer,'image/png'), true);
  assert.equal(P.raster(png.buffer,'image/jpeg'), false);
  png[16] = 10;
  assert.equal(P.raster(png.buffer,'image/png'), false);
  assert.equal(P.raster(new TextEncoder().encode('<svg viewBox="0 0 10 10"></svg>').buffer, 'image/png'), false);
  const jpg = Uint8Array.from(Buffer.from('ffd8ffe0000611223344ffc00011080020003003012200021101031101','hex'));
  assert.equal(P.raster(jpg.buffer, 'image/jpeg'), true);
  assert.equal(P.raster(jpg.slice(0,-1).buffer, 'image/jpeg'), false);
});

// Optional, fully intercepted browser fixture. It never loads the wallet or the IPC bridge.
if (process.env.ZPIXEL_EDGE === '1') test('isolated browser editor, translations, pointer, keyboard, CSP and import', async () => {
  const {chromium} = require('playwright');
  const browser = await chromium.launch({channel:'msedge',headless:true});
  try {
    const page = await browser.newPage();
    const bad = [];
    page.on('console', m => { if (m.type() === 'error') bad.push(m.text()); });
    page.on('pageerror', e => bad.push(String(e)));
    const resources = {
      '/': ['text/html', '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><link rel="stylesheet" href="/community.css"><link rel="stylesheet" href="/z-pixel.css"></head><body><main id="studio"></main><script src="/z-pixel.js"></script></body></html>'],
      '/community.css': ['text/css',readFileSync(resolve(__dirname,'../ui/css/community.css'),'utf8')+'body{display:block;padding:16px}'],
      '/z-pixel.css': ['text/css',readFileSync(resolve(__dirname,'../ui/css/z-pixel.css'),'utf8')],
      '/z-pixel.js': ['application/javascript',readFileSync(resolve(__dirname,'../ui/js/z-pixel.js'),'utf8')]
    };
    await page.route('**/*', route => {
      const url = new URL(route.request().url()), item = resources[url.pathname];
      if (url.origin !== 'https://pixel.invalid' || !item) { bad.push(url.toString()); return route.abort(); }
      return route.fulfill({contentType:item[0],body:item[1],headers:{
        'Content-Security-Policy': "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'none'"
      }});
    });
    await page.goto('https://pixel.invalid/');
    await page.evaluate(() => {
      window.changes = [];
      window.pixel = ZPixel.mount(document.querySelector('main'), {onChange: value => changes.push(value)});
    });
    const current = () => page.evaluate(() => pixel.value());
    assert.equal(await current(), P.templates[0]);
    for (const [lang, text] of [['en','Brush'],['ko','브러시'],['zh-CN','画笔']]) {
      await page.evaluate(lang => {
        document.documentElement.lang = lang;
        window.dispatchEvent(new Event('zecmail-language-change'));
      },lang);
      assert.equal(await page.innerText('.zp-brush'),text);
      for (const width of [268,320,390,490,512,570,644,800]) {
        await page.setViewportSize({width,height:820});
        assert.deepEqual(await page.evaluate(() => Array.from(document.querySelectorAll('html, button, .zp-editor'))
          .filter(el => el.scrollWidth > el.clientWidth + 1).map(el=>el.className||el.tagName)), [], lang+' '+width);
      }
    }
    await page.setViewportSize({width:644,height:780});
    if (process.env.ZPIXEL_SHOT) await page.locator('.zp-editor').screenshot({path:process.env.ZPIXEL_SHOT});
    await page.click('.zp-clear');
    await page.click('.zp-mirror');
    const r = await page.locator('.zp-plane').boundingBox();
    await page.mouse.move(r.x+1,r.y+1);
    await page.mouse.down();
    await page.mouse.move(r.x+1,r.y+r.height-1);
    await page.mouse.up();
    assert.equal(await current(), ('6'+'0'.repeat(30)+'6').repeat(32));
    await page.click('.zp-undo');
    assert.equal(await current(), '0'.repeat(1024));
    await page.click('.zp-redo');
    await page.click('.zp-fill');
    await page.click('.zp-plane');
    assert.equal(await current(), '6'.repeat(1024));
    await page.click('.zp-erase');
    await page.focus('.zp-plane');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Space');
    assert.equal((await current()).match(/0/g).length, 2);
    await page.keyboard.press('Control+z');
    assert.equal(await current(), '6'.repeat(1024));
    await page.locator('.zp-template').nth(3).click();
    assert.equal(await current(), P.templates[3]);
    const png = await page.evaluate(() => ZPixel.avatar('d'.repeat(1024), 128).toDataURL().split(',')[1]);
    await page.setInputFiles('.zp-file',{name:'example.png', mimeType:'image/png',buffer:Buffer.from(png,'base64')});
    await page.waitForFunction(() => pixel.value() === 'd'.repeat(1024));
    await page.click('.zp-undo');
    assert.equal(await current(), P.templates[3]);
    await page.setInputFiles('.zp-file',{name:'wrong.png', mimeType:'image/png',buffer:Buffer.from('<svg/>')});
    await page.waitForFunction(() => document.querySelector('.zp-note').textContent.length > 0);
    assert.equal(await current(), P.templates[3]);
    assert.equal(await page.evaluate(() => changes.every(ZPixel.valid) && changes.at(-1) === pixel.value()), true);
    await page.evaluate(() => pixel.destroy());
    assert.equal(await page.locator('.zp-editor').count(), 0);
    assert.deepEqual(bad, []);
  } finally { await browser.close(); }
});
