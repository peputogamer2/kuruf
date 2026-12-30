// SPDX-License-Identifier: GPL-3.0-or-later
// prevent-setInterval(needle?, delay?): neutraliza setInterval cuyo callback
// (o delay numérico) coincide con needle. Sin argumentos no hace nada.
var raw = a || [];
if (raw.length === 0) {
  // sin argumentos: no-op para no romper la página
} else {
  var needle = raw[0] == null ? '' : String(raw[0]);
  var delayArg = raw.length > 1 && raw[1] != null ? String(raw[1]).trim() : '';
  if (!(needle === '' && delayArg === '')) {
    var re = null;
    try {
      var t = needle.trim();
      if (t.length >= 2 && t.charAt(0) === '/' && t.lastIndexOf('/') > 0) {
        var last = t.lastIndexOf('/');
        var flags = t.slice(last + 1);
        if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(t.slice(1, last), flags);
      }
    } catch (e) { re = null; }
    var matchNeedle = function (text) {
      if (needle === '' || needle === '*') return true;
      if (re) { re.lastIndex = 0; return re.test(text); }
      return text.toLowerCase().indexOf(needle.toLowerCase()) !== -1;
    };
    var wantDelay = /^\d+$/.test(delayArg) ? delayArg : '';
    var numericNeedle = /^\d+$/.test(needle) ? needle : '';
    var win = window;
    var orig = win.setInterval;
    if (typeof orig === 'function') {
      var wrapped = function (cb, delay) {
        var ms = delay === undefined ? 0 : Number(delay);
        if (!isFinite(ms)) ms = 0;
        var hit = false;
        try {
          var text = typeof cb === 'function' ? Function.prototype.toString.call(cb) : String(cb);
          hit = matchNeedle(text) || (numericNeedle !== '' && String(ms) === numericNeedle);
        } catch (e) { hit = false; }
        var delayOk = wantDelay === '' || String(ms) === wantDelay;
        if (hit && delayOk) return 0;
        return orig.apply(win, arguments);
      };
      try {
        Object.defineProperty(win, 'setInterval', { value: wrapped, writable: true, configurable: true, enumerable: true });
      } catch (e) {
        try { win.setInterval = wrapped; } catch (e2) {}
      }
    }
  }
}
