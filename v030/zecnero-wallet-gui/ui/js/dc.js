/* dc.js, adapted from the design bundle's runtime for a strict CSP.
 *
 * Differences from the bundle:
 *   - The markup lives in <template id="dc"> so it is parsed inert: no
 *     inline style or handler attribute is ever applied by the parser.
 *   - Inline styles are written css="..." in the templates and applied
 *     through CSSOM (el.style.cssText), which style-src 'self' allows.
 *     A literal style attribute, even inside an inert <template>, makes
 *     Chromium report a CSP violation while parsing.
 *   - on* attributes are only ever bound as listeners, never written back.
 *   - Holes are filled with text nodes and setAttribute, never innerHTML.
 */
(function () {
  'use strict';

  var HOLE = /\{\{([^}]+)\}\}/g;
  var ONLY_HOLE = /^\s*\{\{([^}]+)\}\}\s*$/;

  function lookup(path, scope, vals) {
    path = path.trim();
    if (path === 'true') return true;
    if (path === 'false') return false;
    if (path === 'null') return null;
    var parts = path.split('.');
    var head = parts[0];
    var cur = Object.prototype.hasOwnProperty.call(scope, head) || head in scope ? scope[head] : vals[head];
    for (var i = 1; i < parts.length && cur != null; i++) cur = cur[parts[i]];
    return cur;
  }

  function fill(str, scope, vals) {
    var only = str.match(ONLY_HOLE);
    if (only) {
      var found = lookup(only[1], scope, vals);
      return only[1].trim() === 'badge' ? window.ZecI18n.t(found) : found;
    }
    return str.replace(HOLE, function (_, p) {
      var v = lookup(p, scope, vals);
      return v == null ? '' : String(v);
    });
  }

  var SKIP = { 'hint-placeholder-count': 1, 'hint-placeholder-val': 1 };

  function build(src, out, scope, vals) {
    for (var i = 0; i < src.childNodes.length; i++) {
      var n = src.childNodes[i];
      if (n.nodeType === 3) {
        out.appendChild(document.createTextNode(fill(window.ZecI18n.staticText(n.nodeValue), scope, vals)));
        continue;
      }
      if (n.nodeType !== 1) continue;
      var tag = n.tagName.toLowerCase();

      if (tag === 'sc-for') {
        var list = fill(n.getAttribute('list') || '', scope, vals);
        var as = n.getAttribute('as') || 'item';
        if (Array.isArray(list)) {
          for (var j = 0; j < list.length; j++) {
            var child = Object.create(scope);
            child[as] = list[j];
            child[as + 'Index'] = j;
            build(n, out, child, vals);
          }
        }
        continue;
      }
      if (tag === 'sc-if') {
        if (fill(n.getAttribute('value') || '', scope, vals)) build(n, out, scope, vals);
        continue;
      }

      var el = n.namespaceURI && n.namespaceURI !== 'http://www.w3.org/1999/xhtml'
        ? document.createElementNS(n.namespaceURI, n.tagName)
        : document.createElement(tag);

      for (var a = 0; a < n.attributes.length; a++) {
        var at = n.attributes[a];
        var name = at.name;
        if (SKIP[name]) continue;
        var input = /^(placeholder|title|aria-label|alt)$/.test(name) ? window.ZecI18n.staticText(at.value) : at.value;
        var val = fill(input, scope, vals);
        if (/^on[a-z]/i.test(name)) {
          if (typeof val === 'function') el.addEventListener(name.slice(2).toLowerCase(), val);
          continue;
        }
        if (val == null || val === false) continue;
        if (name === 'css') { el.style.cssText = String(val); continue; }
        if (name === 'value' && (tag === 'input' || tag === 'textarea')) { el.value = el._dcInit = String(val); continue; }
        if (name === 'checked' && tag === 'input') { el.checked = el._dcInitChecked = !!val; continue; }
        el.setAttribute(name, val === true ? '' : String(val));
      }

      // Template content belongs to an inert document; build from it.
      build(tag === 'template' ? n.content : n, el, scope, vals);
      out.appendChild(el);
    }
  }

  function DCLogic(props, host) {
    this.props = props || {};
    this.state = {};
    this._host = host;
  }
  DCLogic.prototype.setState = function (patch) {
    var next = typeof patch === 'function' ? patch(this.state) : patch;
    for (var k in next) if (Object.prototype.hasOwnProperty.call(next, k)) this.state[k] = next[k];
    this._host.render();
  };
  DCLogic.prototype.renderVals = function () { return {}; };
  DCLogic.prototype.mounted = function () {};
  window.DCLogic = DCLogic;

  window.mountDC = function (opts) {
    var root = document.querySelector('x-dc');
    var tpl = document.getElementById('dc');
    if (!root || !tpl) return;

    // Keep focus and what the user typed or toggled across re-renders.
    // A field the user has not touched takes its new value from the template.
    var host = {
      render: function () {
        var active = document.activeElement && document.activeElement.id;
        var kept = {};
        root.querySelectorAll('input[id],textarea[id]').forEach(function (el) {
          var typed = el.value !== (el._dcInit === undefined ? '' : el._dcInit);
          var toggled = el.type === 'checkbox' && el.checked !== !!el._dcInitChecked;
          kept[el.id] = { typed: typed, v: el.value, init: el._dcInit, toggled: toggled, c: el.checked, s: el.selectionStart, e: el.selectionEnd };
        });
        var vals = logic.renderVals() || {};
        var frag = document.createDocumentFragment();
        build(tpl.content, frag, Object.create(null), vals);
        root.textContent = '';
        root.appendChild(frag);
        window.ZecI18n.syncControls();
        Object.keys(kept).forEach(function (id) {
          var el = document.getElementById(id);
          if (!el || el.hasAttribute('data-reset')) return;
          var k = kept[id];
          if (k.toggled) el.checked = k.c;
          if (k.typed) { el.value = k.v; el._dcInit = k.init; }
          if (id === active) { el.focus(); try { el.setSelectionRange(k.s, k.e); } catch (e) { /* not a text input */ } }
        });
      }
    };
    var logic = new opts.Component(opts.props, host);
    host.render();
    logic.mounted();
    if (document.querySelector('[data-zecmail-language]')) {
      window.addEventListener('zecmail-language-change', function () {
        // Preserve pending settings fields; never restart or call wallet IPC.
        if (typeof logic.keep === 'function') logic.setState(logic.keep());
        else host.render();
      });
    }
  };
})();
