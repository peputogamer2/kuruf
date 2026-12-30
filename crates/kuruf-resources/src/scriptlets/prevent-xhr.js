// SPDX-License-Identifier: GPL-3.0-or-later
// prevent-xhr(needle?, responseText?): intercepta XMLHttpRequest para URLs que
// coinciden con needle y simula una respuesta 200 con responseText.
var raw = a || [];
var needle = raw.length > 0 && raw[0] != null ? String(raw[0]) : '';
var body = raw.length > 1 && raw[1] != null ? String(raw[1]) : '';
var XHR = window.XMLHttpRequest;
if (typeof XHR === 'function' && XHR.prototype && typeof XHR.prototype.open === 'function') {
  var origOpen = XHR.prototype.open;
  var states = new WeakMap();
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
  var defineGetter = function (obj, name, fn) {
    try { Object.defineProperty(obj, name, { configurable: true, enumerable: true, get: fn }); } catch (e) {}
  };
  var defineMethod = function (obj, name, fn) {
    try { Object.defineProperty(obj, name, { configurable: true, writable: true, enumerable: false, value: fn }); }
    catch (e) { try { obj[name] = fn; } catch (e2) {} }
  };
  var ownNames = [
    'readyState', 'status', 'statusText', 'responseText', 'response', 'responseURL',
    'send', 'abort', 'setRequestHeader', 'getAllResponseHeaders', 'getResponseHeader', 'overrideMimeType'
  ];
  var cleanup = function (xhr) {
    for (var i = 0; i < ownNames.length; i++) {
      try { delete xhr[ownNames[i]]; } catch (e) {}
    }
  };
  var fire = function (xhr, name) {
    try {
      var ev = new Event(name);
      xhr.dispatchEvent(ev);
      return;
    } catch (e) {}
    try {
      var handler = xhr['on' + name];
      if (typeof handler === 'function') handler.call(xhr, { type: name, target: xhr, currentTarget: xhr });
    } catch (e) {}
  };
  XHR.prototype.open = function (method, url) {
    var self = this;
    var args = arguments;
    var u = url == null ? '' : String(url);
    if (!matches(u)) {
      try { cleanup(self); } catch (e) {}
      states.delete(self);
      return origOpen.apply(self, args);
    }
    var async = args.length > 2 ? !!args[2] : true;
    var st = { url: u, readyState: 1, responseText: body, responseType: '', async: async, sent: false };
    states.set(self, st);
    defineGetter(self, 'readyState', function () { return st.readyState; });
    defineGetter(self, 'status', function () { return st.readyState >= 2 ? 200 : 0; });
    defineGetter(self, 'statusText', function () { return st.readyState >= 2 ? 'OK' : ''; });
    defineGetter(self, 'responseText', function () { return st.responseText; });
    defineGetter(self, 'response', function () {
      var rt = '';
      try { rt = String(st.responseType || ''); } catch (e) {}
      if (rt === '' || rt === 'text') return st.responseText;
      if (rt === 'json') { try { return JSON.parse(st.responseText); } catch (e) { return null; } }
      return null;
    });
    defineGetter(self, 'responseURL', function () { return st.readyState >= 2 ? st.url : ''; });
    defineMethod(self, 'setRequestHeader', function () {});
    defineMethod(self, 'overrideMimeType', function (m) { try { st.responseType = st.responseType; } catch (e) {} });
    defineMethod(self, 'getAllResponseHeaders', function () { return st.readyState >= 2 ? '' : ''; });
    defineMethod(self, 'getResponseHeader', function () { return null; });
    defineMethod(self, 'abort', function () { st.readyState = 0; st.sent = false; });
    defineMethod(self, 'send', function () {
      if (st.sent) return;
      st.sent = true;
      var run = function () {
        try {
          st.readyState = 2; fire(self, 'readystatechange');
          st.readyState = 3; fire(self, 'readystatechange');
          st.readyState = 4; fire(self, 'readystatechange');
          fire(self, 'load');
          fire(self, 'loadend');
        } catch (e) {}
      };
      if (st.async === false) run();
      else {
        try { setTimeout(run, 0); } catch (e) { run(); }
      }
    });
    // No se llama al open nativo: así no se inicia ninguna petición de red.
    return undefined;
  };
}
