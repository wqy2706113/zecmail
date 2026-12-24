'use strict';
// Usage: node build.cjs ZecMail-Reader.html ZecMail.html [path/to/wasm-bindgen/pkg]
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),zlib=require('node:zlib');
const from=(...args)=>path.resolve(__dirname,...args);
const [viewerFile,output,pkg=from('../wasm-core/pkg')]=process.argv.slice(2);
if(!viewerFile||!output||!/\.html?$/i.test(output)||path.resolve(viewerFile)===path.resolve(output))
  throw Error('Use a separate reader input and wallet HTML output.');
const read=f=>fs.readFileSync(f,'utf8').replace(/\r\n?/g,'\n').replace(/^\uFEFF/,'');
const local=f=>read(from(f));
const sha=s=>"'sha256-"+crypto.createHash('sha256').update(s).digest('base64')+"'";
const base64=b=>Buffer.from(b).toString('base64');
const gzip=b=>base64(zlib.gzipSync(b,{level:9}));
const assets=f=>from('../zecnero-wallet-gui/ui/assets',f);
const reader=read(viewerFile);
const viewerPolicy=reader.match(/http-equiv="Content-Security-Policy" content="([^"]+)"/)?.[1];
const contentHash=directive=>viewerPolicy?.match(new RegExp(directive+" ('sha256-[A-Za-z0-9+/=]+')"))?.[1];
if(!contentHash('script-src')||!contentHash('style-src')||!viewerPolicy.includes("connect-src http://127.0.0.1:8732 https://rpc.zecnero.org https://ipfs.filebase.io/ipfs/ https://gateway.pinata.cloud/ipfs/;")||!reader.includes('id="history-engine"'))throw Error('Use the standalone CSP-pinned reader from release-web/build.cjs');
const glue=read(path.join(pkg,'zecmail.js')),wasm=fs.readFileSync(path.join(pkg,'zecmail_bg.wasm'));
if(!glue.includes('wasm_bindgen')||!glue.includes('dispatch')||!WebAssembly.validate(wasm))throw Error('Invalid wallet package');
const fonts=read(assets('fonts.css')).replaceAll(/url\("(fonts\/[\w-]+\.woff2)"\)/g,(_,f)=>'url("data:font/woff2;base64,'+base64(fs.readFileSync(assets(f)))+'")');
const logo='data:image/svg+xml;base64,'+base64(fs.readFileSync(assets('zecmail.svg')));
const css=fonts+'\n'+local('wallet.css');
const worker=[glue,local('rpc.js'),local('vault.js'),local('worker.js')].join('\n;\n');
const script=[local('store.js'),local('../release-web/history.js'),local('wallet.js')].join('\n;\n');
if(/<\/script|\beval\(|\.innerHTML\b|\.outerHTML\b|__TAURI__/i.test(script)||/<\/style|@import|url\((?!"data:)/i.test(css))throw Error('Unexpected active content');
const csp=["default-src 'none'","script-src "+sha(script)+' '+contentHash('script-src')+" 'wasm-unsafe-eval'",
  "style-src "+sha(css)+' '+contentHash('style-src'),"img-src data: blob:","font-src data:",
  "connect-src https: http://127.0.0.1:* http://localhost:*","frame-src blob:","worker-src blob:",
  "base-uri 'none'","object-src 'none'","form-action 'none'"].join('; ');
const packed=(name,bytes)=>'<script id="'+name+'" type="application/octet-stream">'+gzip(bytes)+'</script>';
const html=[
  '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">',
  '<meta http-equiv="Content-Security-Policy" content="'+csp+'">',
  '<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">',
  '<meta name="color-scheme" content="dark"><meta name="referrer" content="no-referrer">',
  '<meta name="theme-color" content="#101113"><title>Zecmail Masquerade v0.1.5 · Web</title>',
  '<link rel="icon" href="'+logo+'"><style>'+css+'</style></head><body>',
  '<noscript>请用启用 JavaScript 的现代浏览器打开。 Open this file in a browser with JavaScript enabled.</noscript>',
  '<div id="app"></div><dialog id="dialog"></dialog><div id="alert" role="status" hidden></div>',
  '<template id="logo"><img width="41" height="41" src="'+logo+'" alt=""></template>',
  packed('reader',reader),packed('worker',worker),packed('wasm',wasm),
  '<script>'+script+'</script></body></html>'
].join('\n');
fs.mkdirSync(path.dirname(path.resolve(output)),{recursive:true});fs.writeFileSync(output,html);
console.log('Web wallet:',output,Buffer.byteLength(html),'bytes. Includes embedded CSP-pinned viewer and WASM.');
