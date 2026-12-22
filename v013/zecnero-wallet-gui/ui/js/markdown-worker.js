/* This broker has no IPC adapter. Every document gets a fresh dedicated worker.
 * Its executable bytes are fixed at build time. Message text is sent only after
 * the worker starts and reports that it has no desktop or WebView bridge. */
(function () {
  'use strict';
  function restrict() {
    'use strict';
    for (const name of ['window','document','__TAURI__','__TAURI_INTERNALS__',
                        '__TAURI_IPC__','ipc','Android']) {
      if (typeof self[name] !== 'undefined') throw new Error('Unexpected host bridge');
    }
    if (self.webkit?.messageHandlers || self.chrome?.webview) throw new Error('Unexpected host bridge');
    // Defense in depth on top of a separate JS global, no injected bridge or
    // invoke key, no host message relay, and the application's CSP.
    for (const key of ['fetch','XMLHttpRequest','WebSocket','WebTransport','EventSource',
        'Worker','SharedWorker','BroadcastChannel','importScripts','indexedDB','caches',
        'WebSocketStream','RTCPeerConnection','FileSystemHandle','Notification']) {
      for (let target = self; target; target = Object.getPrototypeOf(target)) {
        const prop = Object.getOwnPropertyDescriptor(target, key);
        if (prop && prop.configurable) {
          Object.defineProperty(target, key, {value:undefined, configurable:false, writable:false});
        }
      }
      if (typeof self[key] !== 'undefined') throw new Error('Unsupported worker environment');
    }
  }
  function parser() {
    'use strict';
    // Convert tokens to a small data-only tree. No HTML generator is used.
    function parse(text) {
      if (typeof text !== 'string' || text.length > 4096 ||
          new TextEncoder().encode(text).length > 4096) throw RangeError();
      const tokens = self.marked.lexer(text, {gfm:true, breaks:true});
      let budget = 1200;
      function spend(n = 1) {
        budget -= n;
        if (budget < 0) throw RangeError();
      }
      function walk(items, depth = 0) {
        if (!Array.isArray(items) || depth > 12) throw RangeError();
        const result = [];
        for (const t of items) {
          spend();
          const child = sub => walk(sub, depth + 1);
          switch (t.type) {
            case 'space': break;
            case 'heading': result.push(['h' + t.depth, child(t.tokens)]); break;
            case 'paragraph': result.push(['p', child(t.tokens)]); break;
            case 'blockquote': case 'strong': case 'em': case 'del':
              result.push([t.type, child(t.tokens)]); break;
            case 'hr': case 'br': result.push([t.type]); break;
            case 'list': {
              spend(t.items.length);
              const list = t.items.map(item => ['li', child(item.tokens)]);
              result.push(t.ordered ? ['ol', list, t.start] : ['ul', list]);
              break;
            }
            case 'table': {
              const row = (cells, tag) => {
                if (cells.length > 32) throw RangeError();
                spend(cells.length + 1);
                return ['tr', cells.map(cell => [tag, child(cell.tokens)])];
              };
              result.push(['table', [['thead',[row(t.header,'th')]],
                                      ['tbody', t.rows.map(r => row(r,'td'))]]]);
              break;
            }
            case 'link': case 'image':
              result.push([t.type, t.href, t.text, t.raw]); break;
            case 'code': result.push(['codeblock', t.text, (t.lang || '').slice(0, 40)]); break;
            case 'codespan': result.push(['code', [t.text]]); break;
            case 'text':
              if (t.tokens) result.push(...child(t.tokens));
              else result.push(['text', t.text]);
              break;
            case 'escape': result.push(t.text); break;
            case 'checkbox': result.push(t.checked ? '☑ ' : '☐ '); break;
            case 'html': default: result.push(t.raw || ''); break;
          }
        }
        return result;
      }
      return walk(tokens);
    }
    self.onmessage = function (event) {
      self.onmessage = null;
      try {
        const answer = JSON.stringify(parse(event.data));
        self.postMessage(answer.length <= 65536 ? answer : null);
      } catch (_) {
        self.postMessage(null);
      }
      self.close();
    };
    self.postMessage('ready');
  }

  let program;
  function workerProgram() {
    if (!program) {
      const source = Uint8Array.from(atob(window.ZMarkdownSource), c => c.charCodeAt(0));
      program = new Blob(['(', restrict.toString(), ')();\n',source,'\n;(',parser.toString(),')();\n'],
                         {type:'text/javascript'});
    }
    return program;
  }
  const pending = [], active = new Set();
  function pump() {
    while (active.size < 2 && pending.length) {
      const job = pending.shift();
      if (job.done) continue;
      if (!job.current()) { job.cancel(); continue; }
      active.add(job);
      job.begin();
    }
  }
  function parse(text, current, complete) {
    let worker, url, timer, started = false;
    const job = {done:false, current, begin, cancel:() => finish(null, true)};
    function finish(data, cancel = false) {
      if (job.done) return;
      job.done = true;
      clearTimeout(timer);
      if (worker) {
        worker.onmessage = worker.onerror = worker.onmessageerror = null;
        worker.terminate();
      }
      if (url) URL.revokeObjectURL(url);
      active.delete(job);
      const offset = pending.indexOf(job);
      if (offset !== -1) pending.splice(offset, 1);
      queueMicrotask(pump);
      if (!cancel && current()) complete(data);
    }
    function begin() {
      try {
        url = URL.createObjectURL(workerProgram());
        worker = new Worker(url);
        timer = setTimeout(() => finish(null), 2000);
        worker.onerror = worker.onmessageerror = event => {
          event.preventDefault();
          finish(null);
        };
        worker.onmessage = e => {
          if (job.done || !current()) { job.cancel(); return; }
          if (!started && e.data === 'ready') {
            started = true;
            clearTimeout(timer);
            timer = setTimeout(() => finish(null), 300);
            try { worker.postMessage(text); } catch (_) { finish(null); }
            return;
          }
          // Never process commands or accept arbitrary objects from the worker.
          if (!started || typeof e.data !== 'string' || e.data.length > 65536) {
            finish(null);
            return;
          }
          finish(e.data);
        };
      } catch (_) { finish(null); }
    }
    // The renderer attaches its DOM node immediately after parse() returns.
    // Defer the overflow check callback too, so it can show a real fallback.
    if (pending.length >= 96) queueMicrotask(() => finish(null));
    else {
      pending.push(job);
      queueMicrotask(pump);
    }
    return job.cancel;
  }
  function stop() {
    for (const job of [...active, ...pending]) job.cancel();
  }
  window.ZMarkdownSandbox = Object.freeze({parse, stop});
})();
