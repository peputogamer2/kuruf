// SPDX-License-Identifier: GPL-3.0-or-later
// abort-current-script(chain, needle): aborta la lectura de la propiedad cuando
// el script en ejecución contiene `needle` (regex /.../ o subcadena).
var chain = String(a[0] == null ? '' : a[0]).trim();
if (chain === '') chain = 'document.currentScript';
var needle = a[1] == null ? '' : String(a[1]);
var re = null;
try {
  var trimmed = needle.trim();
  if (trimmed.length >= 2 && trimmed.charAt(0) === '/' && trimmed.lastIndexOf('/') > 0) {
    var last = trimmed.lastIndexOf('/');
    var flags = trimmed.slice(last + 1);
    if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(trimmed.slice(1, last), flags);
  }
} catch (e) { re = null; }
var matches = function (text) {
  if (needle === '' || needle === '*') return true;
  if (re) { re.lastIndex = 0; return re.test(text); }
  return text.toLowerCase().indexOf(needle.toLowerCase()) !== -1;
};
var segs = chain.split('.').map(function (s) { return s.trim(); }).filter(function (s) { return s.length > 0; });
var isObj = function (v) { return v !== null && (typeof v === 'object' || typeof v === 'function'); };
var rootFor = function (name) {
  if (name === 'window' || name === 'self' || name === 'globalThis' || name === 'this') return { obj: window, skip: 1 };
  if (name === 'document') return { obj: document, skip: 1 };
  return null;
};
if (segs.length > 0) {
  var owner = null;
  var prop = '';
  var r = rootFor(segs[0]);
  if (r) {
    owner = r.obj;
    if (segs.length === 1) { prop = ''; } else {
      for (var i = r.skip; i < segs.length - 1; i++) {
        var nv;
        try { nv = owner[segs[i]]; } catch (e) { nv = undefined; }
        if (!isObj(nv)) { owner = null; break; }
        owner = nv;
      }
      prop = segs[segs.length - 1];
    }
  } else {
    var first;
    try { first = window[segs[0]]; } catch (e) { first = undefined; }
    if (segs.length === 1) { owner = window; prop = segs[0]; }
    else if (isObj(first)) {
      owner = first;
      for (var j = 1; j < segs.length - 1; j++) {
        var nx;
        try { nx = owner[segs[j]]; } catch (e) { nx = undefined; }
        if (!isObj(nx)) { owner = null; break; }
        owner = nx;
      }
      prop = segs[segs.length - 1];
    }
  }
  if (owner && prop) {
    var orig = null;
    var o = owner;
    while (o) {
      var d = null;
      try { d = Object.getOwnPropertyDescriptor(o, prop); } catch (e) {}
      if (d) { orig = d; break; }
      try { o = Object.getPrototypeOf(o); } catch (e) { break; }
    }
    var val = orig && !orig.get ? orig.value : undefined;
    var isCurrentScript = prop === 'currentScript' && segs.length === 2 && (segs[0] === 'document' || segs[0] === 'window');
    var getter = function () {
      var cs = null;
      try {
        if (isCurrentScript && orig && typeof orig.get === 'function') cs = orig.get.call(document);
        else cs = document.currentScript;
      } catch (e) { cs = null; }
      if (cs) {
        var txt = '';
        try { txt = String(cs.text || cs.textContent || '') + '\n' + String(cs.src || ''); } catch (e) { txt = ''; }
        if (matches(txt)) throw new ReferenceError('Kuruf: script actual abortado (' + chain + ')');
      }
      if (orig && typeof orig.get === 'function') { return orig.get.call(this); }
      return val;
    };
    var setter = function (v) {
      if (orig && typeof orig.set === 'function') { orig.set.call(this, v); return; }
      val = v;
    };
    try {
      Object.defineProperty(owner, prop, {
        get: getter,
        set: setter,
        configurable: true,
        enumerable: orig ? !!orig.enumerable : false
      });
    } catch (e) {}
  }
}
