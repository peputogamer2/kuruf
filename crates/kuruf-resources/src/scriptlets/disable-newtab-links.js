// SPDX-License-Identifier: GPL-3.0-or-later
// disable-newtab-links: window.open devuelve null y los clics en enlaces con
// target="_blank" navegan en la misma pestaña.
try {
  var noopOpen = function () { return null; };
  try {
    Object.defineProperty(window, 'open', { value: noopOpen, writable: true, configurable: true, enumerable: true });
  } catch (e) {
    try { window.open = noopOpen; } catch (e2) {}
  }
} catch (e) {}
try {
  var onClick = function (ev) {
    try {
      var target = ev.target;
      var anchor = target && typeof target.closest === 'function' ? target.closest('a[target]') : null;
      if (!anchor) return;
      var tgt = '';
      try { tgt = String(anchor.getAttribute('target') || '').trim().toLowerCase(); } catch (e) { tgt = ''; }
      if (tgt !== '_blank') return;
      var href = '';
      try { href = String(anchor.href || ''); } catch (e) { href = ''; }
      ev.preventDefault();
      try { ev.stopImmediatePropagation(); } catch (e) {}
      if (!href || /^javascript:/i.test(href)) return;
      try { window.location.assign(href); }
      catch (e) { try { window.location.href = href; } catch (e2) {} }
    } catch (e) {}
  };
  document.addEventListener('click', onClick, true);
} catch (e) {}
