'use strict';
// Inspect the ARM64 library extracted from the aligned APK. Tauri rewrites HTML
// (nonce placeholders), so compare its references and element inventory. Other
// frontend assets must match the original bytes, including bundled scripts.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');
const crypto = require('node:crypto');
const root = process.argv[3] || path.join(__dirname, '../ui');
const bin = fs.readFileSync(process.argv[2]);
const names = fs.readdirSync(root, {recursive:true}).filter(n => fs.statSync(path.join(root,n)).isFile())
  .map(n => n.replace(/\\/g,'/')).sort();
const digest = crypto.createHash('sha256');
const missing = [];
const attributes = html => Array.from(html.toString().matchAll(/\s(src|href|id)=["']([^"']+)["']/gi),
  m => m[1].toLowerCase() + '=' + m[2]).sort();
assert.ok(names.includes('wallet.html') && names.includes('mail.html') && names.includes('community.html'));
for (const file of names) {
  const src = fs.readFileSync(path.join(root,file));
  const key = Buffer.from('/' + file);
  const html = file.endsWith('.html');
  function decode(offset) {
    try {
      const body = zlib.brotliDecompressSync(bin.subarray(offset, offset + 512*1024),
                                             {maxOutputLength: 1024*1024});
      if (html) {
        if (!body.includes('<html')) return false;
        assert.deepEqual(attributes(body), attributes(src));
      } else if (!body.equals(src)) return false;
      return true;
    } catch { return false; }
  }
  let pos = bin.indexOf(key);
  let found = false;
  if (pos >= 0) {
    while (pos >= 0) {
      if (decode(pos + key.length)) { found = true; break; }
      pos = bin.indexOf(key, pos + 1);
    }
    if (!found && !html) {
      // Linkers can reuse a string or place a compressed block away from its key.
      found = bin.includes(src);
      const n = src.length - 1;
      for (const header of [0x1b,0x5b,0x8b,0x0b,0x6b,0x4b]) {
        if (found) break;
        const prefix = Buffer.from([header,n&255,(n>>8)&255]);
        for (let i=bin.indexOf(prefix);i>=0;i=bin.indexOf(prefix,i+1)) {
          if (decode(i)) { found = true; break; }
        }
      }
    }
  }
  if (!found) missing.push(file);
  digest.update(file + '\0').update(src);
}
assert.deepEqual(missing, [], 'Missing or different embedded resources: ' + missing.join(', '));
console.log('Verified ' + names.length + ' embedded frontend assets including ' +
  names.filter(x=>x.endsWith('.html')).length + ' HTML pages (references and IDs).');
console.log('Source UI inventory SHA256 ' + digest.digest('hex'));
