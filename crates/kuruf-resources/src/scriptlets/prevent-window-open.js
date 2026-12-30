// SPDX-License-Identifier: GPL-3.0-or-later
// prevent-window-open(pattern?, delay?): window.open devuelve null cuando la URL
// coincide con pattern (o siempre si está vacío). `delay` (ms) retrasa el inicio
// de la neutralización.
var raw = a || [];
var pattern = raw.length > 0 && raw[0] != null ? String(raw[0]).trim() : '';
var delayRaw = raw.length > 1 && raw[1] != null ? String(raw[1]).trim() : '';
var delay = /^\d+$/.test(delayRaw) ? parseInt(delayRaw, 10) : 0;
var re = null;
try {
  if (pattern.length >= 2 && pattern.charAt(0) === '/' && pattern.lastIndexOf('/') > 0) {
    var last = pattern.lastIndexOf('/');
    var flags = pattern.slice(last + 1);
    if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(pattern.slice(1, last), flags);
  }
} catch (e) { re = null; }
var matches = function (u) {
  if (pattern === '' || pattern === '*') return true;
  if (re) { re.lastIndex = 0; return re.test(u); }
  return u.toLowerCase().indexOf(pattern.toLowerCase()) !== -1;
};
var win = window;
var orig = win.open;
var install = function () {
  var wrapped = function (url) {
    var u = url == null ? '' : String(url);
    if (matches(u)) return null;
    if (typeof orig === 'function') return orig.apply(win, arguments);
    return null;
  };
  try {
    Object.defineProperty(win, 'open', { value: wrapped, writable: true, configurable: true, enumerable: true });
  } catch (e) {
    try { win.open = wrapped; } catch (e2) {}
  }
};
if (delay > 0) {
  try { setTimeout(install, delay); } catch (e) { install(); }
} else {
  install();
}
