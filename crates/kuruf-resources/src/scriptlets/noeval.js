// SPDX-License-Identifier: GPL-3.0-or-later
// noeval: sustituye window.eval por una función que devuelve undefined.
try {
  var noop = function () { return undefined; };
  try {
    Object.defineProperty(window, 'eval', { value: noop, writable: true, configurable: true, enumerable: false });
  } catch (e) {
    try { window.eval = noop; } catch (e2) {}
  }
} catch (e) {}
