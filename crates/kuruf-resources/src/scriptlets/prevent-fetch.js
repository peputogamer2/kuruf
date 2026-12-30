// SPDX-License-Identifier: GPL-3.0-or-later
// prevent-fetch(needle?, responseBody?): sustituye fetch por una Response falsa
// cuando la URL coincide con needle (o siempre si needle está vacío).
var raw = a || [];
var needle = raw.length > 0 && raw[0] != null ? String(raw[0]) : '';
var body = raw.length > 1 && raw[1] != null ? String(raw[1]) : '';
var win = window;
var orig = win.fetch;
if (typeof orig === 'function') {
  var re = null;
  try {
    var t = needle.trim();
    if (t.length >= 2 && t.charAt(0) === '/' && t.lastIndexOf('/') > 0) {
      var last = t.lastIndexOf('/');
      var flags = t.slice(last + 1);
      if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(t.slice(1, last), flags);
    }
  } catch (e) { re = null; }
  var matches = function (u) {
    if (needle === '' || needle === '*') return true;
    if (re) { re.lastIndex = 0; return re.test(u); }
    return u.toLowerCase().indexOf(needle.toLowerCase()) !== -1;
  };
  var makeFake = function () {
    try {
      if (typeof Response === 'function') {
        return new Response(body, { status: 200, statusText: 'OK', headers: { 'Content-Type': 'text/plain' } });
      }
    } catch (e) {}
    return {
      ok: true,
      status: 200,
      statusText: 'OK',
      url: '',
      body: null,
      headers: { get: function () { return 'text/plain'; } },
      text: function () { return Promise.resolve(body); },
      json: function () { return Promise.resolve().then(function () { return JSON.parse(body); }); },
      arrayBuffer: function () { return Promise.resolve(new ArrayBuffer(0)); },
      clone: function () { return makeFake(); }
    };
  };
  var wrapped = function (input) {
    var u = '';
    try {
      if (typeof input === 'string') u = input;
      else if (input && typeof input.url === 'string') u = input.url;
      else u = String(input);
    } catch (e) { u = ''; }
    if (matches(u)) {
      try { return Promise.resolve(makeFake()); } catch (e) {}
    }
    return orig.apply(win, arguments);
  };
  try {
    Object.defineProperty(win, 'fetch', { value: wrapped, writable: true, configurable: true, enumerable: true });
  } catch (e) {
    try { win.fetch = wrapped; } catch (e2) {}
  }
}
