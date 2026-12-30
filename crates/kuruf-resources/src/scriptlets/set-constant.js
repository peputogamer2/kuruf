// SPDX-License-Identifier: GPL-3.0-or-later
// set-constant(chain, value, mode?): fija una propiedad a una constante.
var chain = String(a[0] == null ? '' : a[0]).trim();
if (chain !== '') {
  var rawValue = a[1] == null ? '' : String(a[1]).trim();
  var mode = a[2] == null ? '' : String(a[2]).trim();
  var value;
  switch (rawValue) {
    case 'true': value = true; break;
    case 'false': value = false; break;
    case 'null': value = null; break;
    case 'undefined': value = undefined; break;
    case 'emptyArr': value = []; break;
    case 'emptyObj': value = {}; break;
    case 'noopFunc': value = function () {}; break;
    case 'noopPromise': value = Promise.resolve(); break;
    case 'noopStr': value = ''; break;
    case 'emptyStr': value = ''; break;
    case 'trueFunc': value = function () { return true; }; break;
    case 'falseFunc': value = function () { return false; }; break;
    default:
      if (/^-?\d+(\.\d+)?$/.test(rawValue)) {
        value = Number(rawValue);
      } else if (rawValue.length >= 2 &&
          ((rawValue.charAt(0) === '{' && rawValue.charAt(rawValue.length - 1) === '}') ||
           (rawValue.charAt(0) === '[' && rawValue.charAt(rawValue.length - 1) === ']'))) {
        try { value = JSON.parse(rawValue); } catch (e) { value = rawValue; }
      } else if (rawValue.length >= 2 &&
          ((rawValue.charAt(0) === "'" && rawValue.charAt(rawValue.length - 1) === "'") ||
           (rawValue.charAt(0) === '"' && rawValue.charAt(rawValue.length - 1) === '"'))) {
        value = rawValue.slice(1, -1);
      } else {
        value = rawValue;
      }
  }
  var produce = function () {
    if (mode === 'asFunction') {
      return function () { return value; };
    }
    if (mode === 'asCallback') {
      return function (cb) {
        if (typeof cb === 'function') {
          try { cb(value); } catch (e) {}
        }
      };
    }
    return value;
  };
  var isObj = function (v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); };
  var defineConstant = function (owner, prop) {
    var desc = { get: function () { return produce(); }, set: function () {}, configurable: false, enumerable: true };
    try { Object.defineProperty(owner, prop, desc); return true; } catch (e) {}
    var proto = null;
    try { proto = Object.getPrototypeOf(owner); } catch (e) {}
    while (proto) {
      try { Object.defineProperty(proto, prop, desc); return true; } catch (e) {}
      try { proto = Object.getPrototypeOf(proto); } catch (e) { break; }
    }
    return false;
  };
  var install = function (obj, idx) {
    if (!isObj(obj) || idx < 0 || idx >= segs.length) return;
    var prop = segs[idx];
    if (idx === segs.length - 1) { defineConstant(obj, prop); return; }
    var next;
    try { next = obj[prop]; } catch (e) { return; }
    if (isObj(next)) { install(next, idx + 1); return; }
    if (next !== undefined) return;
    var stored = next;
    try {
      Object.defineProperty(obj, prop, {
        configurable: true,
        enumerable: true,
        get: function () { return stored; },
        set: function (v) { stored = v; try { install(v, idx + 1); } catch (e) {} }
      });
    } catch (e) {}
  };
  var segs = chain.split('.').map(function (s) { return s.trim(); }).filter(function (s) { return s.length > 0; });
  if (segs.length > 0) {
    var rootFor = function (name) {
      if (name === 'window' || name === 'self' || name === 'globalThis' || name === 'this') return { obj: window, skip: 1 };
      if (name === 'document') return { obj: document, skip: 1 };
      return null;
    };
    var r = rootFor(segs[0]);
    if (r) {
      if (r.skip < segs.length) install(r.obj, r.skip);
    } else {
      var has = false;
      try { has = segs[0] in window; } catch (e) {}
      if (has) {
        var cur;
        try { cur = window[segs[0]]; } catch (e) {}
        if (segs.length === 1) defineConstant(window, segs[0]);
        else if (isObj(cur)) install(cur, 1);
      } else if (segs.length === 1) {
        defineConstant(window, segs[0]);
      } else {
        var storedRoot = undefined;
        try {
          Object.defineProperty(window, segs[0], {
            configurable: true,
            enumerable: true,
            get: function () { return storedRoot; },
            set: function (v) { storedRoot = v; try { install(v, 1); } catch (e) {} }
          });
        } catch (e) {}
      }
    }
  }
}
