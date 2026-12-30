// SPDX-License-Identifier: GPL-3.0-or-later
//! Prueba funcional del runtime procedural (`cosmetic_runtime.js`) ejecutando
//! el JS generado en Node sobre un DOM mínimo simulado. Si Node no está
//! disponible, el test se omite sin fallar.

use kuruf_adblock::FilterEngine;
use std::process::Command;

const HARNESS: &str = r#"
'use strict';
const fs = require('fs');
const vm = require('vm');
const runtimePath = process.argv[2];

let failures = 0;
function check(label, cond) {
  if (!cond) { failures++; console.log('FAIL: ' + label); }
}

class Style {
  constructor() { this._p = {}; this.cssText = ''; }
  setProperty(k, v) { this._p[k] = v; }
  getPropertyValue(k) { return this._p[k] || ''; }
}

class El {
  constructor(tag, attrs, text) {
    this.nodeType = 1;
    this.tagName = tag.toUpperCase();
    this.nodeName = this.tagName;
    this.attrs = Object.assign({}, attrs || {});
    this.children = [];
    this.childNodes = [];
    this.parentNode = null;
    this.parentElement = null;
    this.style = new Style();
    this._ownText = text || '';
  }
  get textContent() {
    let t = this._ownText;
    for (const c of this.childNodes) t += c.textContent;
    return t;
  }
  removeChild(c) {
    const i = this.childNodes.indexOf(c);
    if (i >= 0) this.childNodes.splice(i, 1);
    const j = this.children.indexOf(c);
    if (j >= 0) this.children.splice(j, 1);
    c.parentNode = null;
    c.parentElement = null;
    return c;
  }
  append(c) {
    if (c.nodeType === 3) { c.parentNode = this; c.parentElement = this; this.childNodes.push(c); return c; }
    c.parentNode = this; c.parentElement = this; this.children.push(c); this.childNodes.push(c); return c;
  }
  getAttribute(n) { return Object.prototype.hasOwnProperty.call(this.attrs, n) ? this.attrs[n] : null; }
  get attributes() { return Object.keys(this.attrs).map(k => ({ name: k, value: this.attrs[k] })); }
  get nextElementSibling() {
    if (!this.parentElement) return null;
    const sib = this.parentElement.children;
    const i = sib.indexOf(this);
    return i >= 0 && i + 1 < sib.length ? sib[i + 1] : null;
  }
  matches(sel) { return matchSimple(this, sel); }
  querySelectorAll(sel) {
    const out = [];
    const walk = (node) => {
      for (const c of node.children) {
        if (matchSimple(c, sel)) out.push(c);
        walk(c);
      }
    };
    walk(this);
    return out;
  }
}

function matchSimple(el, sel) {
  sel = String(sel).trim();
  if (sel === '*') return true;
  if (sel === '') return false;
  let i = 0;
  const n = sel.length;
  const tagM = /^[a-zA-Z][a-zA-Z0-9-]*/.exec(sel);
  if (tagM) {
    if (el.tagName.toLowerCase() !== tagM[0].toLowerCase()) return false;
    i = tagM[0].length;
  }
  while (i < n) {
    const c = sel.charAt(i);
    if (c === '.') {
      const m = /^\.([\w-]+)/.exec(sel.slice(i));
      if (!m) return false;
      const cls = ' ' + String(el.attrs['class'] || '') + ' ';
      if (cls.indexOf(' ' + m[1] + ' ') === -1) return false;
      i += m[0].length;
    } else if (c === '#') {
      const m = /^#([\w-]+)/.exec(sel.slice(i));
      if (!m) return false;
      if (el.attrs['id'] !== m[1]) return false;
      i += m[0].length;
    } else if (c === '[') {
      const end = sel.indexOf(']', i);
      if (end < 0) return false;
      let body = sel.slice(i + 1, end).trim();
      let val = null;
      const eq = body.indexOf('=');
      if (eq >= 0) {
        val = body.slice(eq + 1).trim();
        body = body.slice(0, eq).trim();
        if (val.length >= 2 && ((val[0] === '"' && val[val.length - 1] === '"') || (val[0] === "'" && val[val.length - 1] === "'"))) {
          val = val.slice(1, -1);
        }
      }
      if (!Object.prototype.hasOwnProperty.call(el.attrs, body)) return false;
      if (val !== null && el.attrs[body] !== val) return false;
      i = end + 1;
    } else {
      return false;
    }
  }
  return true;
}

const root = new El('html');
const body = new El('body');
root.append(body);
const all = [];
function add(tag, attrs, text, parent) {
  const el = new El(tag, attrs, text);
  (parent || body).append(el);
  all.push(el);
  return el;
}

const item1 = add('div', { class: 'item' }, 'Sponsored ad');
const item2 = add('div', { class: 'item' }, 'Normal content');
const promoWrap = add('div', { class: 'wrap' });
const promo = add('div', { class: 'promo' }, '12345', promoWrap);
const outer = add('div', { class: 'outer' });
const middle = add('div', { class: 'middle' }, '', outer);
const child = add('div', { class: 'child' }, 'x', middle);
const attr1 = add('div', { class: 'attr', 'data-ad': 'ad-123' }, '');
const attr2 = add('div', { class: 'attr', 'data-ad': 'ok' }, '');
const xad = add('div', { id: 'xad' }, '');
const cssy1 = add('div', { class: 'cssy', 'data-display': 'block' }, '');
const cssy2 = add('div', { class: 'cssy', 'data-display': 'none' }, '');
const promoTitle = add('span', { class: 'promo-title' }, 'Promo');
const styled = add('div', { class: 'styled' }, '');
const removable = add('div', { class: 'removable' }, '');
const container = add('div', { class: 'container' });
const targetDirect = add('span', { class: 'target' }, 'direct', container);
const innerWrap = add('div', { class: 'inner' }, '', container);
const targetNested = add('span', { class: 'target' }, 'nested', innerWrap);
const otherTarget = add('span', { class: 'target' }, 'outside');

const observers = [];
class FakeMutationObserver {
  constructor(cb) { this.cb = cb; observers.push(this); }
  observe() {}
  disconnect() {}
}

const doc = {
  readyState: 'complete',
  documentElement: root,
  querySelectorAll(sel) { return root.querySelectorAll(sel); },
  addEventListener() {},
  evaluate(expr) {
    const res = [];
    const m = /^\/\/([a-zA-Z*][\w-]*)?\[@([\w-]+)="([^"]*)"\]$/.exec(expr.trim());
    if (m) {
      const tag = m[1] && m[1] !== '*' ? m[1].toLowerCase() : null;
      for (const el of all) {
        if ((!tag || el.tagName.toLowerCase() === tag) && el.attrs[m[2]] === m[3]) res.push(el);
      }
    }
    return { snapshotLength: res.length, snapshotItem(i) { return res[i] || null; } };
  }
};

function isHidden(el) { return el.style.getPropertyValue('display') === 'none'; }

const sandbox = {
  document: doc,
  MutationObserver: FakeMutationObserver,
  requestAnimationFrame: (fn) => { fn(); return 1; },
  setTimeout: (fn) => { fn(); return 1; },
  location: { pathname: '/promo/page', search: '' },
  getComputedStyle(el, pseudo) {
    return {
      getPropertyValue(prop) {
        if (pseudo === '::before') return el.attrs['data-before-' + prop] || '';
        if (prop === 'display') return el.attrs['data-display'] || '';
        return '';
      }
    };
  },
  console,
};
sandbox.window = sandbox;
const ctx = vm.createContext(sandbox);
const code = fs.readFileSync(runtimePath, 'utf8');
vm.runInContext(code, ctx);

check('item con :has-text se oculta', isHidden(item1));
check('item normal no se oculta', !isHidden(item2));
check(':contains oculta', isHidden(promoTitle));
check(':min-text-length oculta', isHidden(promo));
check(':upward(2) oculta el abuelo', isHidden(outer) && !isHidden(middle) && !isHidden(child));
check(':matches-attr oculta sólo el que casa', isHidden(attr1) && !isHidden(attr2));
check(':xpath oculta', isHidden(xad));
check(':matches-css oculta', isHidden(cssy1) && !isHidden(cssy2));
check(':style aplica estilo y no oculta', styled.style.cssText.indexOf('color: red') !== -1 && !isHidden(styled));
check(':remove quita del DOM', removable.parentNode === null);
check('combinador > sólo hijos directos', isHidden(targetDirect) && !isHidden(targetNested) && !isHidden(otherTarget));

// Mutación: se añade un elemento nuevo y el observer debe aplicar el selector.
const late = add('div', { class: 'item' }, 'Sponsored más tarde');
check('elemento nuevo aún no oculto', !isHidden(late));
for (const o of observers) o.cb([{ type: 'childList', addedNodes: [late] }]);
check('MutationObserver oculta el elemento nuevo', isHidden(late));

console.log(failures === 0 ? 'RUNTIME_OK' : ('RUNTIME_FAILURES=' + failures));
process.exit(failures === 0 ? 0 : 1);
"#;

#[test]
fn procedural_runtime_hides_expected_elements_in_node() {
    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !node_ok {
        eprintln!("node no disponible; se omite la prueba funcional del runtime");
        return;
    }

    let mut e = FilterEngine::new();
    e.add_filter_list(
        "t",
        "##.item:has-text(Sponsored)\n\
         ##.promo:min-text-length(5)\n\
         ##.child:upward(2)\n\
         ##.attr:matches-attr(data-ad=/^ad-/)\n\
         ##:xpath(//div[@id=\"xad\"])\n\
         ##.cssy:matches-css(display: block)\n\
         ##.promo-title:contains(Promo)\n\
         ##.styled:style(color: red)\n\
         ##.removable:remove()\n\
         ##div.container:matches-attr(class=container) > span.target\n",
    );
    let res = e.cosmetic_for("https://example.com/promo/page");
    assert_eq!(res.procedural_selectors.len(), 10);
    assert!(!res.js.is_empty());

    let dir = std::env::temp_dir().join(format!("kuruf-runtime-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runtime_path = dir.join("runtime.js");
    let harness_path = dir.join("harness.js");
    std::fs::write(&runtime_path, &res.js).unwrap();
    std::fs::write(&harness_path, HARNESS).unwrap();
    let output = Command::new("node")
        .arg(&harness_path)
        .arg(&runtime_path)
        .output()
        .expect("ejecutar node");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&harness_path);
    let _ = std::fs::remove_file(&runtime_path);
    let _ = std::fs::remove_dir(&dir);
    assert!(
        output.status.success() && stdout.contains("RUNTIME_OK"),
        "el runtime procedural falló:\nstdout: {stdout}\nstderr: {stderr}"
    );
}
