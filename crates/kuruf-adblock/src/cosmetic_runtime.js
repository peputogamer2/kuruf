// SPDX-License-Identifier: GPL-3.0-or-later
// Runtime procedural propio de Kürüf. El motor incrusta la lista de selectores
// procedurales en la variable SELECTORS del inicio. Aplica los selectores al
// DOM, oculta los elementos que casan y observa mutaciones.
(function () {
  try {
    var SELECTORS = /*__KURUF_SELECTORS__*/[];
    if (!SELECTORS || !SELECTORS.length) return;
    if (typeof document === 'undefined') return;

    // Operadores reconocidos (los más largos primero para el emparejamiento).
    var OPS = [
      'matches-css-before', 'matches-css-after', 'min-text-length', 'matches-attr',
      'matches-path', 'matches-css', 'watch-attr', 'has-text', 'contains',
      'upward', 'xpath', 'remove', 'style', 'others'
    ];

    function unique(list) {
      var seen = [];
      var out = [];
      for (var i = 0; i < list.length; i++) {
        var item = list[i];
        if (!item) continue;
        var idx = seen.indexOf(item);
        if (idx === -1) { seen.push(item); out.push(item); }
      }
      return out;
    }

    // Encuentra el paréntesis de cierre de una llamada abierta en `open`.
    function findClose(sel, open) {
      var depth = 0;
      var quote = '';
      for (var i = open; i < sel.length; i++) {
        var ch = sel.charAt(i);
        if (quote) {
          if (ch === '\\') { i++; continue; }
          if (ch === quote) quote = '';
          continue;
        }
        if (ch === '"' || ch === "'") { quote = ch; continue; }
        if (ch === '(') depth++;
        else if (ch === ')') { depth--; if (depth === 0) return i; }
      }
      return -1;
    }

    function matchOp(sel, i) {
      if (sel.charAt(i) !== ':') return null;
      for (var k = 0; k < OPS.length; k++) {
        var name = OPS[k];
        if (sel.substr(i + 1, name.length) === name && sel.charAt(i + 1 + name.length) === '(') {
          return name;
        }
      }
      return null;
    }

    // Trocea un selector en partes: { combinator, base, ops: [{name, arg}] }.
    function parseSelector(sel) {
      var parts = [];
      var base = '';
      var ops = [];
      var pendingComb = null;
      var i = 0;
      var n = sel.length;
      var quote = '';
      var paren = 0;
      var bracket = 0;
      function flush() {
        if (base.trim() === '' && ops.length === 0) return;
        parts.push({ combinator: parts.length === 0 ? null : (pendingComb || ' '), base: base, ops: ops });
        base = '';
        ops = [];
        pendingComb = null;
      }
      while (i < n) {
        var ch = sel.charAt(i);
        if (quote) {
          base += ch;
          if (ch === '\\' && i + 1 < n) { base += sel.charAt(i + 1); i += 2; continue; }
          if (ch === quote) quote = '';
          i++;
          continue;
        }
        if (ch === '"' || ch === "'") { quote = ch; base += ch; i++; continue; }
        if (ch === '[') { bracket++; base += ch; i++; continue; }
        if (ch === ']') { if (bracket > 0) bracket--; base += ch; i++; continue; }
        if (ch === '(') { paren++; base += ch; i++; continue; }
        if (ch === ')') { if (paren > 0) paren--; base += ch; i++; continue; }
        if (paren === 0 && bracket === 0) {
          if (ch === ':') {
            var op = matchOp(sel, i);
            if (op) {
              var open = i + 1 + op.length;
              var close = findClose(sel, open);
              if (close !== -1) {
                ops.push({ name: op, arg: sel.slice(open + 1, close) });
                i = close + 1;
                continue;
              }
            }
          } else if (ch === '>' || ch === '+' || ch === '~') {
            flush();
            pendingComb = ch;
            i++;
            continue;
          } else if (/\s/.test(ch)) {
            // Los espacios sólo separan partes si ya hay contenido o si no hay
            // un combinador explícito pendiente.
            var rest = sel.slice(i);
            var nextNonSpace = rest.search(/\S/);
            if (nextNonSpace === -1) { i = n; break; }
            var nextCh = rest.charAt(nextNonSpace);
            if (base.trim() !== '' || ops.length > 0) {
              flush();
              pendingComb = ' ';
            }
            i += nextNonSpace;
            if (nextCh === '>' || nextCh === '+' || nextCh === '~') continue;
            continue;
          }
        }
        base += ch;
        i++;
      }
      flush();
      return parts;
    }

    function queryAll(root, selector) {
      try {
        return Array.prototype.slice.call(root.querySelectorAll(selector));
      } catch (e) { return []; }
    }

    function directChildren(parent, selector) {
      var out = [];
      var kids = parent && parent.children ? parent.children : [];
      for (var i = 0; i < kids.length; i++) {
        try { if (kids[i].matches(selector)) out.push(kids[i]); } catch (e) {}
      }
      return out;
    }

    // Crea un predicado a partir de un argumento tipo uBO: /regex/flags,
    // "literal" o literal (subcadena case-insensitive).
    function makeMatcher(arg, exact) {
      var s = String(arg == null ? '' : arg).trim();
      if (s.length >= 2 && s.charAt(0) === '/') {
        var last = s.lastIndexOf('/');
        if (last > 0) {
          var flags = s.slice(last + 1);
          if (/^[dgimsuvy]*$/.test(flags)) {
            try {
              var re = new RegExp(s.slice(1, last), flags);
              return { regex: true, test: function (t) { re.lastIndex = 0; return re.test(String(t)); } };
            } catch (e) {}
          }
        }
      }
      var txt = s;
      if (txt.length >= 2 &&
          ((txt.charAt(0) === '"' && txt.charAt(txt.length - 1) === '"') ||
           (txt.charAt(0) === "'" && txt.charAt(txt.length - 1) === "'"))) {
        txt = txt.slice(1, -1);
      }
      var lower = txt.toLowerCase();
      if (exact) {
        return { regex: false, literal: lower, test: function (t) { return String(t).toLowerCase() === lower; } };
      }
      return { regex: false, literal: lower, test: function (t) { return String(t).toLowerCase().indexOf(lower) !== -1; } };
    }

    function textOf(el) {
      try { return el.textContent || ''; } catch (e) { return ''; }
    }

    function applyUpward(list, arg) {
      var a = String(arg == null ? '' : arg).trim();
      var out = [];
      if (/^\d+$/.test(a)) {
        var steps = parseInt(a, 10);
        for (var i = 0; i < list.length; i++) {
          var cur = list[i];
          for (var s = 0; s < steps && cur; s++) cur = cur.parentElement;
          if (cur) out.push(cur);
        }
        return unique(out);
      }
      if (a === '') return list;
      for (var j = 0; j < list.length; j++) {
        var node = list[j] ? list[j].parentElement : null;
        while (node) {
          var ok = false;
          try { ok = node.matches(a); } catch (e) { ok = false; }
          if (ok) { out.push(node); break; }
          node = node.parentElement;
        }
      }
      return unique(out);
    }

    function applyXPath(arg) {
      var out = [];
      var expr = String(arg == null ? '' : arg).trim();
      if (!expr) return out;
      try {
        var snap = document.evaluate(expr, document, null, 7, null);
        for (var i = 0; i < snap.snapshotLength; i++) {
          var node = snap.snapshotItem(i);
          if (node && node.nodeType === 1) out.push(node);
        }
      } catch (e) {}
      return unique(out);
    }

    function applyMatchesCss(list, arg, pseudo) {
      var raw = String(arg == null ? '' : arg);
      var colon = raw.indexOf(':');
      if (colon < 0) return list;
      var prop = raw.slice(0, colon).trim();
      var matcher = makeMatcher(raw.slice(colon + 1), false);
      var out = [];
      for (var i = 0; i < list.length; i++) {
        var el = list[i];
        var value = '';
        try {
          var cs = window.getComputedStyle(el, pseudo || null);
          if (cs) {
            value = cs.getPropertyValue(prop);
            if (!value && cs[prop]) value = cs[prop];
          }
        } catch (e) { value = ''; }
        if (value !== '' && matcher.test(value)) out.push(el);
      }
      return out;
    }

    function attrNameMatcher(arg) {
      var m = makeMatcher(arg, false);
      if (m.regex) return m;
      var lower = m.literal;
      return { regex: false, literal: lower, test: function (t) { return String(t).toLowerCase() === lower; } };
    }

    function applyMatchesAttr(list, arg) {
      var raw = String(arg == null ? '' : arg).trim();
      if (!raw) return list;
      var eq = raw.indexOf('=');
      var attrPart = eq < 0 ? raw : raw.slice(0, eq).trim();
      var valuePart = eq < 0 ? null : raw.slice(eq + 1).trim();
      var nameMatcher = attrNameMatcher(attrPart);
      var valueMatcher = valuePart === null || valuePart === '' ? null : makeMatcher(valuePart, false);
      var out = [];
      for (var i = 0; i < list.length; i++) {
        var el = list[i];
        var matched = false;
        try {
          var attrs = el.attributes || [];
          for (var a = 0; a < attrs.length; a++) {
            if (!nameMatcher.test(attrs[a].name)) continue;
            if (!valueMatcher || valueMatcher.test(attrs[a].value)) { matched = true; break; }
          }
        } catch (e) { matched = false; }
        if (matched) out.push(el);
      }
      return out;
    }

    function applyMatchesPath(list, arg) {
      var path = '';
      try { path = String(location.pathname || '') + String(location.search || ''); } catch (e) { path = ''; }
      var matcher = makeMatcher(arg, false);
      return matcher.test(path) ? list : [];
    }

    function removeElement(el) {
      try { if (el && el.parentNode) el.parentNode.removeChild(el); } catch (e) {}
    }

    // Aplica un operador a la lista de candidatos. Puede devolver una lista
    // nueva o vacía (para :remove() y :style(), que actúan directamente).
    function applyOp(list, op) {
      var name = op.name;
      var arg = op.arg;
      if (name === 'has-text' || name === 'contains') {
        var m = makeMatcher(arg, false);
        var out1 = [];
        for (var i = 0; i < list.length; i++) {
          if (m.test(textOf(list[i]))) out1.push(list[i]);
        }
        return out1;
      }
      if (name === 'min-text-length') {
        var n = parseInt(String(arg).trim(), 10);
        if (isNaN(n) || n < 0) return list;
        var out2 = [];
        for (var j = 0; j < list.length; j++) {
          if (textOf(list[j]).length >= n) out2.push(list[j]);
        }
        return out2;
      }
      if (name === 'upward') return applyUpward(list, arg);
      if (name === 'xpath') return applyXPath(arg);
      if (name === 'matches-css') return applyMatchesCss(list, arg, null);
      if (name === 'matches-css-before') return applyMatchesCss(list, arg, '::before');
      if (name === 'matches-css-after') return applyMatchesCss(list, arg, '::after');
      if (name === 'matches-attr') return applyMatchesAttr(list, arg);
      if (name === 'matches-path') return applyMatchesPath(list, arg);
      if (name === 'remove') {
        for (var k = 0; k < list.length; k++) removeElement(list[k]);
        return [];
      }
      if (name === 'style') {
        var css = String(arg == null ? '' : arg);
        var out3 = [];
        for (var s = 0; s < list.length; s++) {
          try {
            if (list[s] && list[s].style) {
              list[s].style.cssText = String(list[s].style.cssText || '') + ';' + css;
              out3.push(list[s]);
            }
          } catch (e) {}
        }
        return { styled: out3 };
      }
      // watch-attr, others y desconocidos: degradan sin efecto.
      return list;
    }

    function isNodeList(x) { return x && !x.styled; }

    function runSpec(spec) {
      var results = [];
      for (var pi = 0; pi < spec.length; pi++) {
        var part = spec[pi];
        var base = part.base.trim() || '*';
        var cands = [];
        if (pi === 0) {
          cands = queryAll(document, base);
        } else {
          var comb = part.combinator || ' ';
          for (var r = 0; r < results.length; r++) {
            var prev = results[r];
            if (comb === ' ') {
              cands = cands.concat(queryAll(prev, base));
            } else if (comb === '>') {
              cands = cands.concat(directChildren(prev, base));
            } else if (comb === '+') {
              var sib = prev.nextElementSibling;
              if (sib) {
                try { if (sib.matches(base)) cands.push(sib); } catch (e) {}
              }
            } else if (comb === '~') {
              var s2 = prev.nextElementSibling;
              while (s2) {
                try { if (s2.matches(base)) cands.push(s2); } catch (e) {}
                s2 = s2.nextElementSibling;
              }
            }
          }
          cands = unique(cands);
        }
        var list = cands;
        for (var oi = 0; oi < part.ops.length; oi++) {
          var res = applyOp(list, part.ops[oi]);
          if (!isNodeList(res)) { list = []; } else { list = res; }
        }
        results = list;
      }
      return results;
    }

    var hiddenSet = typeof WeakSet === 'function' ? new WeakSet() : null;
    function alreadyHidden(el) {
      if (hiddenSet) { if (hiddenSet.has(el)) return true; hiddenSet.add(el); return false; }
      if (el.__kurufHidden) return true;
      try { el.__kurufHidden = true; } catch (e) {}
      return false;
    }
    function hideElement(el) {
      try {
        if (!el || !el.style || alreadyHidden(el)) return;
        el.style.setProperty('display', 'none', 'important');
      } catch (e) {}
    }

    var specs = [];
    for (var si = 0; si < SELECTORS.length; si++) {
      try {
        var parsed = parseSelector(String(SELECTORS[si]));
        if (parsed.length > 0) specs.push(parsed);
      } catch (e) {}
    }
    if (specs.length === 0) return;

    function applyAll() {
      for (var i = 0; i < specs.length; i++) {
        var els;
        try { els = runSpec(specs[i]); } catch (e) { els = []; }
        for (var j = 0; j < els.length; j++) hideElement(els[j]);
      }
    }

    var scheduled = false;
    function schedule() {
      if (scheduled) return;
      scheduled = true;
      var run = function () { scheduled = false; try { applyAll(); } catch (e) {} };
      if (typeof requestAnimationFrame === 'function') {
        try { requestAnimationFrame(run); return; } catch (e) {}
      }
      try { setTimeout(run, 16); } catch (e) { run(); }
    }

    try {
      if (typeof MutationObserver === 'function' && document) {
        var mo = new MutationObserver(function () { schedule(); });
        mo.observe(document, { childList: true, subtree: true, characterData: true });
      }
    } catch (e) {}
    applyAll();
    try {
      document.addEventListener('DOMContentLoaded', function () { try { applyAll(); } catch (e) {} }, true);
    } catch (e) {}
    try {
      if (typeof window !== 'undefined' && window.addEventListener) {
        window.addEventListener('load', function () { try { applyAll(); } catch (e) {} }, true);
      }
    } catch (e) {}
  } catch (e) {}
})();
