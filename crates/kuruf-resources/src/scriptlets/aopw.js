// SPDX-License-Identifier: GPL-3.0-or-later
// abort-on-property-write(chain): define un setter que lanza ReferenceError.
var chain = String(a[0] == null ? '' : a[0]).trim();
if (chain !== '') {
  var segs = chain.split('.').map(function (s) { return s.trim(); }).filter(function (s) { return s.length > 0; });
  var isObj = function (v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); };
  var fail = function () { return new ReferenceError('Kuruf: escritura abortada de ' + chain); };
  var findDesc = function (obj, prop) {
    var o = obj;
    while (o) {
      var d = null;
      try { d = Object.getOwnPropertyDescriptor(o, prop); } catch (e) {}
      if (d) return d;
      try { o = Object.getPrototypeOf(o); } catch (e) { break; }
    }
    return null;
  };
  var defineAbortWrite = function (owner, prop) {
    var orig = findDesc(owner, prop);
    var val = orig && !orig.get ? orig.value : undefined;
    var getter = function () {
      if (orig && orig.get) { try { return orig.get.call(this); } catch (e) { return undefined; } }
      return val;
    };
    var setter = function () { throw fail(); };
    var desc = { get: getter, set: setter, configurable: true, enumerable: orig ? !!orig.enumerable : false };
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
    if (idx === segs.length - 1) { defineAbortWrite(obj, prop); return; }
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
  var rootFor = function (name) {
    if (name === 'window' || name === 'self' || name === 'globalThis' || name === 'this') return { obj: window, skip: 1 };
    if (name === 'document') return { obj: document, skip: 1 };
    return null;
  };
  var start = 0;
  var root = null;
  var r = segs.length > 0 ? rootFor(segs[0]) : null;
  if (r) { root = r.obj; start = r.skip; }
  if (root) {
    if (start < segs.length) install(root, start);
  } else if (segs.length > 0) {
    var has = false;
    try { has = segs[0] in window; } catch (e) {}
    if (has) {
      var cur;
      try { cur = window[segs[0]]; } catch (e) {}
      if (segs.length === 1) defineAbortWrite(window, segs[0]);
      else if (isObj(cur)) install(cur, 1);
    } else if (segs.length === 1) {
      defineAbortWrite(window, segs[0]);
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
