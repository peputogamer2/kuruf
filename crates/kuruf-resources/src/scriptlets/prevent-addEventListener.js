// SPDX-License-Identifier: GPL-3.0-or-later
// prevent-addEventListener(type, pattern): impide registrar listeners cuyo tipo
// coincide (o `*`/vacío) y cuyo código fuente coincide con pattern.
var raw = a || [];
if (raw.length > 0) {
  var typeArg = raw[0] == null ? '' : String(raw[0]).trim();
  var patternArg = raw.length > 1 && raw[1] != null ? String(raw[1]) : '';
  if (!(typeArg === '' && patternArg === '')) {
    var re = null;
    try {
      var t = patternArg.trim();
      if (t.length >= 2 && t.charAt(0) === '/' && t.lastIndexOf('/') > 0) {
        var last = t.lastIndexOf('/');
        var flags = t.slice(last + 1);
        if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(t.slice(1, last), flags);
      }
    } catch (e) { re = null; }
    var matchType = function (type) {
      return typeArg === '' || typeArg === '*' || String(type).toLowerCase() === typeArg.toLowerCase();
    };
    var matchListener = function (listener) {
      if (patternArg === '' || patternArg === '*') return true;
      var text = '';
      try {
        if (typeof listener === 'function') text = Function.prototype.toString.call(listener);
        else if (listener && typeof listener.handleEvent === 'function') text = Function.prototype.toString.call(listener.handleEvent);
        else text = String(listener);
      } catch (e) { text = ''; }
      if (re) { re.lastIndex = 0; return re.test(text); }
      return text.toLowerCase().indexOf(patternArg.toLowerCase()) !== -1;
    };
    var ET = window.EventTarget;
    if (ET && ET.prototype && typeof ET.prototype.addEventListener === 'function') {
      var orig = ET.prototype.addEventListener;
      ET.prototype.addEventListener = function (type, listener) {
        try {
          if (matchType(type) && matchListener(listener)) return undefined;
        } catch (e) {}
        return orig.apply(this, arguments);
      };
    }
  }
}
