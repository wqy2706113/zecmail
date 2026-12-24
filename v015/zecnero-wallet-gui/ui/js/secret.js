/* Helpers for fields holding secrets: read once, then blank the field. */
(function () {
  'use strict';
  window.takeField = function (id) {
    var el = document.getElementById(id);
    if (!el) return '';
    var v = el.value;
    el.value = '';
    return v;
  };
  window.wipeFields = function () {
    document.querySelectorAll('input[type=password],textarea').forEach(function (el) { el.value = ''; });
  };
  window.addEventListener('pagehide', window.wipeFields);
})();
