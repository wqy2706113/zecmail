'use strict';
// Usage: node build.cjs snapshot.json|- output.html
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),zlib=require('node:zlib');
const clean=require('./public.cjs');
const [input,output]=process.argv.slice(2);
if(!input || !output || !/\.html?$/i.test(output)) throw Error('Usage: node build.cjs snapshot.json|- output.html');
const from=(...args)=>path.resolve(__dirname,...args);
const ui=(s)=>from('../zecnero-wallet-gui/ui',s);
const read=f=>fs.readFileSync(f,'utf8').replace(/\r\n?/g,'\n').replace(/^\uFEFF/,'');
const data=(f,type)=>'data:'+type+';base64,'+fs.readFileSync(f).toString('base64');
const sha=s=>"'sha256-"+crypto.createHash('sha256').update(s).digest('base64')+"'";
const snapshot=input==='-'?null:clean(JSON.parse(read(input)));
const source=JSON.stringify(snapshot).replaceAll('<','\\u003c');
const css=read(ui('assets/fonts.css')).replaceAll(/url\("(fonts\/[\w-]+\.woff2)"\)/g,(_,f)=>'url("'+data(ui('assets/'+f),'font/woff2')+'")')+
  [read(ui('css/z-chart.css')),read(ui('css/z-pixel.css')),read(from('viewer.css'))].join('\n');
// The viewer has no example chart or transaction preview feature. Preserve
// the desktop projection and chart implementation without those entry points.
const chart=read(ui('js/z-chart.js'))
  .replace(/    demo:\[[\s\S]*?    guide:/,'    guide:')
  .replace(/  \/\/ Deterministic offline[\s\S]*?  const stamp =/,'  const stamp =')
  .replace(', demo = false','')
  .replace(/      shell\.classList\.toggle\('zmc-demo'[^]*?const rows = demo \? sample\(\) : data;/,'      const rows = data;')
  .replace(/      if \(demo\) left\.append[^\n]*\n      else if /,'      if ')
  .replace(",button(t('demo'),()=>{demo=true; build();},'preview')",'')
  .replace(/^      if \(demo\) banner\.append[^\n]+\n/m,'')
  .replace("demo ? t('sampleNote') : t('sales')","t('sales')")
  .replace("demo ? t('sample') : 'UTC'","'UTC'")
  .replace(/      if \(demo\) \{[^]*?\n      \}\n/,'')
  .replace('        if (data.length) demo=false;\n        if (!demo) build();','        build();')
  .replace(/^    sales:.*$/m,"    sales:['Completed sales in this snapshot across all identities.','仅统计快照中已成交的 Z 身份，汇总所有编号。','스냅샷의 모든 신원 거래를 집계합니다.'],")
  .replace(/^    empty:.*$/m,"    empty:['No completed sales in this snapshot','当前快照暂无成交记录','스냅샷에 거래 기록이 없습니다.'],");
const model=read(ui('js/community-model.js'))
  .replace(/  \/\/ The wallet computes[\s\S]*?  function build\(/,'  function build(')
  .replace('tags, previewFee, boards','tags, boards');
const pixel=read(ui('js/z-pixel.js')).replace('value: () => encode(pixels),','value: () => encode(pixels), load: value => replace(decode(value)),');
const marks=read(ui('js/community-boards.js')).match(/  const marks = (\{[\s\S]*?\n  \});/)[1];
const pkg=process.argv[4]||from('../wasm-core/pkg');
const glue=read(path.join(pkg,'zecmail.js')),wasm=fs.readFileSync(path.join(pkg,'zecmail_bg.wasm'));
if(!glue.includes('read_block')||!WebAssembly.validate(wasm))throw Error('A wasm-bindgen package with read_block is required');
const engine=Buffer.from(glue+'\n;\n'+read(from('history-worker.js'))).toString('base64');
const core=zlib.gzipSync(wasm,{level:9}).toString('base64');
const script=[model,pixel,chart,read(from('public.cjs')),read(from('history.js')),read(from('pictures.js')),'const boardIcons='+marks+';',read(from('viewer.js'))].join('\n;\n');
if(/<\/script|previewFee|sample\(\)|\bdemo\b|\.innerHTML\b|\.outerHTML\b|\.fetch\(|XMLHttpRequest|__TAURI__/i.test(script)
  || /<\/style|@import|url\((?!"data:)/i.test(css) || !pixel.includes('load: value => replace(decode(value))'))
  throw Error('Unexpected source changes, check offline bundle');
const csp=["default-src 'none'","script-src "+sha(script)+" 'wasm-unsafe-eval'","style-src "+sha(css),"img-src data: blob:","font-src data:",
  "connect-src http://127.0.0.1:8732 https://rpc.zecnero.org https://ipfs.filebase.io/ipfs/ https://gateway.pinata.cloud/ipfs/","worker-src blob:","base-uri 'none'","object-src 'none'","form-action 'none'"].join('; ');
const logo=data(ui('assets/zecmail.svg'),'image/svg+xml');
const license=[read(from('../zecnero-wallet-gui/LICENSE-MIT')),read(ui('assets/fonts/OFL.txt'))].join('\n').replaceAll('&','&amp;').replaceAll('<','&lt;');
const result=[
  '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">',
  '<meta http-equiv="Content-Security-Policy" content="'+csp+'">',
  '<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">',
  '<meta name="color-scheme" content="dark"><meta name="referrer" content="no-referrer">',
  '<meta name="theme-color" content="#101113"><title>Zecmail Masquerade v0.1.5 · Viewer</title>',
  '<link rel="icon" href="'+logo+'"><style>'+css+'</style></head><body>',
  '<noscript>请用启用 JavaScript 的现代浏览器打开。 Open this file in a browser with JavaScript enabled.</noscript>',
  '<div id="app"></div><dialog id="detail"></dialog><div id="notice" role="status" hidden></div>',
  '<template id="logo"><img width="41" height="41" src="'+logo+'" alt=""></template>',
  '<template id="licenses"><pre>'+license+'</pre></template>',
  '<script type="application/json" id="snapshot">'+source+'</script>',
  '<script id="history-engine" type="application/octet-stream">'+engine+'</script>',
  '<script id="history-core" type="application/octet-stream">'+core+'</script>',
  '<script>'+script+'</script></body></html>'
].join('\n');
fs.mkdirSync(path.dirname(path.resolve(output)),{recursive:true});
fs.writeFileSync(output,result);
console.log('Viewer:',output,Buffer.byteLength(result),'bytes,',snapshot?.events.length||0,'public events,',Object.keys(snapshot?.zid.registry.assets||{}).length,'portraits');
