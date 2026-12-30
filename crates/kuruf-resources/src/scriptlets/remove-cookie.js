// SPDX-License-Identifier: GPL-3.0-or-later
// remove-cookie(needle?): caduca las cookies accesibles (todas o las que
// coinciden con needle: regex /.../ o subcadena case-insensitive).
var raw = a || [];
var needle = raw.length > 0 && raw[0] != null ? String(raw[0]) : '';
var re = null;
try {
  var t = needle.trim();
  if (t.length >= 2 && t.charAt(0) === '/' && t.lastIndexOf('/') > 0) {
    var last = t.lastIndexOf('/');
    var flags = t.slice(last + 1);
    if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(t.slice(1, last), flags);
  }
} catch (e) { re = null; }
var matchesName = function (name) {
  if (needle === '' || needle === '*') return true;
  if (re) { re.lastIndex = 0; return re.test(name); }
  return name.toLowerCase().indexOf(needle.toLowerCase()) !== -1;
};
var expire = function (name) {
  var host = '';
  try { host = String(location.hostname || ''); } catch (e) {}
  var pathname = '/';
  try { pathname = String(location.pathname || '/'); } catch (e) {}
  var domains = [''];
  if (host && !/^[\d.]+$/.test(host) && host.indexOf(':') === -1) {
    var labels = host.split('.');
    for (var i = 0; i < labels.length; i++) {
      var d = labels.slice(i).join('.');
      if (d) { domains.push(d); domains.push('.' + d); }
    }
  }
  var paths = ['/'];
  var dirs = pathname.split('/');
  var acc = '';
  for (var j = 1; j < dirs.length; j++) {
    if (!dirs[j]) continue;
    acc += '/' + dirs[j];
    paths.push(acc);
  }
  var base = name + '=; expires=Thu, 01 Jan 1970 00:00:00 GMT; max-age=0';
  var write = function (value) { try { document.cookie = value; } catch (e) {} };
  for (var p = 0; p < paths.length; p++) {
    for (var k = 0; k < domains.length; k++) {
      write(base + '; path=' + paths[p] + (domains[k] ? '; domain=' + domains[k] : ''));
    }
  }
};
var sweep = function () {
  var all = '';
  try { all = String(document.cookie || ''); } catch (e) { all = ''; }
  if (!all) return;
  var items = all.split(';');
  for (var i = 0; i < items.length; i++) {
    var part = items[i];
    var eq = part.indexOf('=');
    var name = (eq >= 0 ? part.slice(0, eq) : part).trim();
    if (name && matchesName(name)) expire(name);
  }
};
try {
  sweep();
  try { document.addEventListener('DOMContentLoaded', sweep, true); } catch (e) {}
  try { window.addEventListener('load', sweep, true); } catch (e) {}
  var attempts = 0;
  var timer = setInterval(function () {
    sweep();
    attempts += 1;
    if (attempts >= 4) { try { clearInterval(timer); } catch (e) {} }
  }, 1000);
  if (timer && typeof timer.unref === 'function') timer.unref();
} catch (e) {}
