// Keep the third-party parser as inert data in privileged pages. No runtime fetch.
const fs = require('node:fs');
const path = require('node:path');
const hash = require('node:crypto').createHash('sha256');
const src = fs.readFileSync(path.join(__dirname,'vendor/marked.umd.js'), 'utf8').replace(/\r\n/g, '\n');
if (hash.update(src).digest('hex') !== '0db7abc826b5ac76f6ed11951ae34074ba50438ce6ea8d52889203779e5cbbad')
  throw new Error('Review the pinned parser before changing its digest.');
const dest = path.join(__dirname,'../ui/vendor/marked-source.js');
const code = '// Generated with tools/build-markdown-source.cjs. Marked 17.0.5, MIT, see marked-LICENSE.md.\n' +
  "Object.defineProperty(window,'ZMarkdownSource',{value:'" + Buffer.from(src).toString('base64') + "'});\n";
if (process.argv.includes('--check')) {
  require('node:assert/strict').ok(fs.readFileSync(dest, 'utf8').replace(/\r\n/g,'\n') === code, 'Stale Markdown asset');
} else fs.writeFileSync(dest, code);
