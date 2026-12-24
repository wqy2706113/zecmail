// Compare the decoded programs byte-for-byte with this build's outputs.
'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),zlib=require('node:zlib');
const [pkg,viewerFile,walletFile]=process.argv.slice(2);
const source=file=>fs.readFileSync(file,'utf8').replace(/\r\n?/g,'\n').replace(/^\uFEFF/,'');
const glued=files=>Buffer.from([source(path.join(pkg,'zecmail.js')),
  ...files.map(file=>source(path.resolve(__dirname,'..',file)))].join('\n;\n'));
const wasm=fs.readFileSync(path.join(pkg,'zecmail_bg.wasm'));
assert.ok(WebAssembly.validate(wasm),'Invalid built module');
function extract(html,id,gzip=true){
  const tag='<script id="'+id+'" type="application/octet-stream">';
  const segments=html.split(tag);
  assert.equal(segments.length,2,'Missing or duplicate '+id);
  const bytes=Buffer.from(segments[1].split('</script>',1)[0],'base64');
  return gzip?zlib.gunzipSync(bytes):bytes;
}
const viewer=source(viewerFile),wallet=source(walletFile);
assert.ok(extract(wallet,'reader').equals(Buffer.from(viewer)),'Embedded viewer differs from standalone');
assert.ok(extract(viewer,'history-core').equals(wasm),'Viewer WASM mismatch');
assert.ok(extract(wallet,'wasm').equals(wasm),'Wallet WASM mismatch');
assert.ok(extract(viewer,'history-engine',false).equals(glued(['release-web/history-worker.js'])),'Reader JS mismatch');
assert.ok(extract(wallet,'worker').equals(glued(['web-wallet/rpc.js','web-wallet/vault.js','web-wallet/worker.js'])),'Wallet JS mismatch');
console.log('PASS freshly compiled WASM, bindgen glue and workers match both HTML files');
