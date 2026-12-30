// SPDX-License-Identifier: GPL-3.0-or-later
//! Pruebas funcionales de los scriptlets: el JS generado por `scriptlet_js` se
//! ejecuta en Node sobre un entorno mínimo simulado. Si Node no está
//! disponible, el test se omite sin fallar.

use kuruf_resources::scriptlet_js;
use std::process::Command;

const HARNESS: &str = r#"
'use strict';
const fs = require('fs');
const vm = require('vm');
const realSetTimeout = setTimeout;

const JS = {};
new Function('JS', fs.readFileSync(process.argv[2], 'utf8'))(JS);

let ok = 0;
let fail = 0;
function check(label, cond) {
  if (cond) { ok++; } else { fail++; console.log('FAIL: ' + label); }
}

function makeCtx(extra, useExtraAsDocument) {
  const defs = {
    console,
    document: { addEventListener() {}, cookie: '' },
    location: { hostname: 'sub.example.com', pathname: '/a/b', assign(url) { defs.__assigned = url; }, href: '' },
    setTimeout(fn, ms) { defs.__calls.push(['setTimeout', ms]); return 42; },
    setInterval(fn, ms) { defs.__calls.push(['setInterval', ms]); return 43; },
    clearInterval() {},
    __calls: [],
  };
  Object.assign(defs, extra || {});
  defs.window = defs;
  return vm.createContext(defs);
}
function run(id, ctx) { vm.runInContext(JS[id], ctx); }

function makeCookieDocument() {
  return {
    _c: {},
    addEventListener() {},
    get cookie() { return Object.keys(this._c).map(k => k + '=' + this._c[k]).join('; '); },
    set cookie(v) {
      v = String(v);
      if (/expires=Thu, 01 Jan 1970/.test(v)) {
        delete this._c[v.split('=')[0].trim()];
      } else {
        const i = v.indexOf('=');
        if (i > 0) this._c[v.slice(0, i)] = v.slice(i + 1);
      }
    }
  };
}

function makeXHRClass() {
  function XHR() { this.__listeners = {}; this.onreadystatechange = null; this.onload = null; this.onloadend = null; }
  XHR.prototype.open = function (method, url) { this.__nativeOpened = url; };
  XHR.prototype.send = function () { this.__nativeSent = true; };
  XHR.prototype.setRequestHeader = function () {};
  XHR.prototype.getAllResponseHeaders = function () { return ''; };
  XHR.prototype.getResponseHeader = function () { return null; };
  XHR.prototype.abort = function () {};
  XHR.prototype.overrideMimeType = function () {};
  XHR.prototype.addEventListener = function (t, fn) { (this.__listeners[t] = this.__listeners[t] || []).push(fn); };
  XHR.prototype.dispatchEvent = function (ev) {
    const ls = this.__listeners[ev.type] || [];
    for (const fn of ls) fn.call(this, ev);
    const h = this['on' + ev.type];
    if (typeof h === 'function') h.call(this, ev);
    return true;
  };
  return XHR;
}
class FakeEvent { constructor(type) { this.type = type; } }

async function main() {
  // --- set-constant ---
  {
    const c = makeCtx();
    run('set_constant_bool', c);
    check('set-constant true', vm.runInContext('foo', c) === true);
    run('set_constant_lazy', c);
    vm.runInContext('window.win = {}; window.win.bar = {};', c);
    check('set-constant lazy emptyArr', Array.isArray(vm.runInContext('win.bar.baz', c)));
    run('set_constant_fn', c);
    check('set-constant asFunction', vm.runInContext('fnval()', c) === 42);
    run('set_constant_cb', c);
    check('set-constant asCallback', vm.runInContext('(function(){ var r = null; cbval(function(v){ r = v; }); return r; })()', c) === 'hello');
    run('set_constant_obj', c);
    check('set-constant emptyObj', typeof vm.runInContext('objval', c) === 'object');
    run('set_constant_promise', c);
    check('set-constant noopPromise', vm.runInContext('np && typeof np.then === "function"', c) === true);
    run('set_constant_noop', c);
    check('set-constant noopFunc', typeof vm.runInContext('nf', c) === 'function');
  }
  // --- aopr / aopw ---
  {
    const c = makeCtx();
    vm.runInContext('window.obj = { x: 1, y: 2 };', c);
    run('aopr', c);
    let threw = false;
    try { vm.runInContext('obj.x', c); } catch (e) { threw = e.name === 'ReferenceError'; }
    check('aopr lanza ReferenceError', threw);
    check('aopr no afecta a otras propiedades', vm.runInContext('obj.y', c) === 2);
    run('aopr_lazy', c);
    vm.runInContext('window.missing = { deep: {} };', c);
    let threw2 = false;
    try { vm.runInContext('missing.deep.prop', c); } catch (e) { threw2 = e.name === 'ReferenceError'; }
    check('aopr cadena diferida', threw2);
    run('aopw', c);
    let threw3 = false;
    try { vm.runInContext('obj.w = 5', c); } catch (e) { threw3 = e.name === 'ReferenceError'; }
    check('aopw lanza ReferenceError', threw3);
    check('aopw deja leer', vm.runInContext('obj.y', c) === 2);
  }
  // --- acis ---
  {
    const c = makeCtx();
    let cs = null;
    Object.defineProperty(c.document, 'currentScript', { configurable: true, get() { return cs; } });
    run('acis', c);
    cs = { text: 'var x = 1; // ads.js', src: '' };
    let threw = false;
    try { vm.runInContext('document.currentScript', c); } catch (e) { threw = e.name === 'ReferenceError'; }
    check('acis aborta si needla coincide', threw);
    cs = { text: 'var x = 1;', src: '' };
    check('acis deja pasar si no coincide', vm.runInContext('document.currentScript && document.currentScript.text', c) === 'var x = 1;');
    run('acis_empty', c);
    cs = { text: 'cualquier cosa', src: '' };
    let threw2 = false;
    try { vm.runInContext('zz', c); } catch (e) { threw2 = e.name === 'ReferenceError'; }
    check('acis sin needle aborta siempre', threw2);
  }
  // --- timers ---
  {
    const c = makeCtx();
    run('timers_timeout', c);
    check('prevent-setTimeout defuses matching', vm.runInContext('setTimeout(function(){ return "ads-loader"; }, 50)', c) === 0 && c.__calls.length === 0);
    check('prevent-setTimeout passes other', vm.runInContext('setTimeout(function(){ return "other"; }, 50)', c) === 42 && c.__calls.length === 1);
    const cd = makeCtx();
    run('timers_timeout_delay', cd);
    check('prevent-setTimeout delay filter', vm.runInContext('setTimeout(function(){ return "ads"; }, 100)', cd) === 0 && vm.runInContext('setTimeout(function(){ return "ads"; }, 101)', cd) === 42);
    run('timers_timeout_noargs', c);
    const callsBefore = c.__calls.length;
    check('prevent-setTimeout sin args es no-op', vm.runInContext('setTimeout(function(){ return 1; }, 5)', c) === 42);
    void callsBefore;
    run('timers_user_numeric', c);
    check('prevent-setTimeout needle numérico casa con delay', vm.runInContext('setTimeout(function(){ return 1; }, 3000)', c) === 0 && vm.runInContext('setTimeout(function(){ return 1; }, 3001)', c) === 42);
    run('timers_interval', c);
    check('prevent-setInterval regex', vm.runInContext('setInterval(function(){ return "TRACKER"; }, 10)', c) === 0 && vm.runInContext('setInterval(function(){ return "ok"; }, 10)', c) === 43);
  }
  // --- fetch / xhr / json-prune ---
  {
    const c = makeCtx({ fetch(u) { c.__calls.push(['fetch', u]); return Promise.resolve('orig'); } });
    run('fetch_ads', c);
    vm.runInContext('fetch("https://x.com/ads.js").then(r => r.text()).then(t => { globalThis.__body = t; }); fetch("https://x.com/ok.js").then(r => { globalThis.__ok = r; });', c);
    await new Promise(r => realSetTimeout(r, 30));
    check('prevent-fetch defuses matching', vm.runInContext('typeof __body !== "undefined" && __body === ""', c) && c.__ok === 'orig');
    check('prevent-fetch passes other', c.__calls.some(x => x[1] === 'https://x.com/ok.js'));
    const c2 = makeCtx({ fetch(u) { return Promise.resolve('orig'); } });
    run('fetch_all', c2);
    vm.runInContext('fetch("https://x.com/ads.js").then(r => r.status).then(s => { globalThis.__st = s; }); fetch("https://x.com/ads.js").then(r => r.text()).then(t => { globalThis.__body = t; });', c2);
    await new Promise(r => realSetTimeout(r, 30));
    check('prevent-fetch sin needle + body', vm.runInContext('__st === 200 && __body === "hola"', c2));
  }
  {
    const XHR = makeXHRClass();
    const c = makeCtx({ XMLHttpRequest: XHR, Event: FakeEvent }, false);
    c.setTimeout = (fn) => { fn(); return 1; };
    run('xhr_ads', c);
    const xhr = new XHR();
    const events = [];
    xhr.addEventListener('load', () => events.push('load-listener'));
    xhr.onload = () => events.push('onload');
    xhr.onreadystatechange = () => events.push('rsc' + xhr.readyState);
    xhr.open('GET', 'https://x.test/ads/data', true);
    xhr.send();
    check('prevent-xhr simula respuesta', xhr.readyState === 4 && xhr.status === 200 && xhr.responseText === 'blocked-body' && xhr.__nativeOpened === undefined && xhr.__nativeSent === undefined);
    check('prevent-xhr dispara eventos', events.indexOf('load-listener') !== -1 && events.indexOf('onload') !== -1 && events.indexOf('rsc4') !== -1);
    const xhr2 = new XHR();
    xhr2.open('GET', 'https://x.test/ok', true);
    xhr2.send();
    check('prevent-xhr deja pasar otras URLs', xhr2.__nativeOpened === 'https://x.test/ok' && xhr2.__nativeSent === true);
  }
  {
    const c = makeCtx({ JSON, Response: globalThis.Response });
    run('prune_basic', c);
    check('json-prune parse', JSON.stringify(vm.runInContext('JSON.parse(JSON.stringify({ ads: 1, foo: { bar: 2, keep: 3 }, x: 4 }))', c)) === '{"foo":{"keep":3},"x":4}');
    check('json-prune anidado', JSON.stringify(vm.runInContext('JSON.parse(JSON.stringify({ partner: { trackingUrl: "t", id: 1 } }))', c)) === '{"partner":{"id":1}}');
    const c2 = makeCtx({ JSON, Response: globalThis.Response });
    run('prune_array', c2);
    check('json-prune array wildcard', JSON.stringify(vm.runInContext('JSON.parse(JSON.stringify({ items: [{ ad: 1, x: 1 }, { ad: 2, y: 2 }, 3] }))', c2)) === '{"items":[{"x":1},{"y":2},3]}');
    const c3 = makeCtx({ JSON, Response: globalThis.Response });
    run('prune_required', c3);
    check('json-prune required ausente', vm.runInContext('JSON.parse(JSON.stringify({ a: 1 })).a', c3) === 1);
    check('json-prune required presente', vm.runInContext('JSON.parse(JSON.stringify({ a: 1, req: true })).a', c3) === undefined);
    const c4 = makeCtx({ JSON, Response: globalThis.Response });
    run('prune_required', c4);
    vm.runInContext('new Response(JSON.stringify({ a: 1, req: true, keep: 2 })).json().then(d => { globalThis.__d = d; });', c4);
    await new Promise(r => realSetTimeout(r, 20));
    check('json-prune Response.prototype.json', vm.runInContext('__d && __d.a === undefined && __d.keep === 2', c4));
  }
  // --- noeval / nowebrtc / window.open / newtab ---
  {
    const c = makeCtx({ RTCPeerConnection: function () {}, webkitRTCPeerConnection: function () {}, open() { return 'orig-open'; } });
    run('noeval', c);
    check('noeval devuelve undefined', vm.runInContext('window.eval("1+1")', c) === undefined);
    run('nowebrtc', c);
    check('nowebrtc anula', vm.runInContext('typeof RTCPeerConnection === "undefined" && typeof webkitRTCPeerConnection === "undefined"', c));
    run('window_open', c);
    check('prevent-window-open bloquea match', vm.runInContext('window.open("https://x.com/popup/1")', c) === null);
    check('prevent-window-open deja pasar', vm.runInContext('window.open("https://x.com/ok")', c) === 'orig-open');
    const c2 = makeCtx({ open() { return 'orig-open'; } });
    run('newtab', c2);
    check('disable-newtab-links open null', vm.runInContext('window.open("x")', c2) === null);
    // Click en enlace target=_blank: preventDefault + navegación en la misma pestaña.
    let clickHandler = null;
    c2.document.addEventListener = function (type, fn) { if (type === 'click') clickHandler = fn; };
    run('newtab', c2);
    let prevented = false;
    const fakeAnchor = { getAttribute(n) { return n === 'target' ? '_blank' : null; }, href: 'https://dest.test/p' };
    clickHandler({ target: { closest() { return fakeAnchor; } }, preventDefault() { prevented = true; }, stopImmediatePropagation() {} });
    check('disable-newtab-links navega en misma pestaña', prevented && c2.__assigned === 'https://dest.test/p');
  }
  // --- prevent-addEventListener ---
  {
    const c = makeCtx();
    function ET() {}
    ET.prototype.addEventListener = function (type, fn) { (this.__l = this.__l || []).push([type, fn]); };
    c.EventTarget = ET;
    run('addEventListener', c);
    vm.runInContext('var t = new EventTarget(); t.addEventListener("click", function adsHandler(){}); t.addEventListener("click", function okHandler(){}); t.addEventListener("mouseover", function adsOther(){});', c);
    check('prevent-addEventListener filtra', vm.runInContext('t.__l.length', c) === 2 && vm.runInContext('t.__l[0][1].name', c) === 'okHandler' && vm.runInContext('t.__l[1][1].name', c) === 'adsOther');
  }
  // --- cookies ---
  {
    const c = makeCtx({ document: makeCookieDocument() });
    c.document.cookie = 'session=abc';
    c.document.cookie = 'ad_id=1';
    run('remove_cookie', c);
    check('remove-cookie sólo las que casan', c.document.cookie === 'session=abc');
    run('remove_cookie_all', c);
    check('remove-cookie sin needle borra todas', c.document.cookie === '');
    run('set_cookie', c);
    check('set-cookie escribe', c.document.cookie === 'foo=bar; path=/');
  }

  console.log('OK=' + ok + ' FAIL=' + fail);
  process.exit(fail ? 1 : 0);
}

main().catch(e => { console.log('HARNESS ERROR', e && e.stack); process.exit(2); });
"#;

#[test]
fn scriptlets_behave_as_expected_in_node() {
    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !node_ok {
        eprintln!("node no disponible; se omiten las pruebas funcionales de scriptlets");
        return;
    }

    let arg = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let cases: Vec<(&str, &str, Vec<String>)> = vec![
        ("set_constant_bool", "set-constant", arg(&["foo", "true"])),
        (
            "set_constant_lazy",
            "set-constant",
            arg(&["win.bar.baz", "emptyArr"]),
        ),
        (
            "set_constant_fn",
            "set-constant",
            arg(&["fnval", "42", "asFunction"]),
        ),
        (
            "set_constant_cb",
            "set-constant",
            arg(&["cbval", "hello", "asCallback"]),
        ),
        (
            "set_constant_obj",
            "set-constant",
            arg(&["objval", "emptyObj"]),
        ),
        (
            "set_constant_promise",
            "set-constant",
            arg(&["np", "noopPromise"]),
        ),
        (
            "set_constant_noop",
            "set-constant",
            arg(&["nf", "noopFunc"]),
        ),
        ("aopr", "aopr", arg(&["obj.x"])),
        ("aopr_lazy", "aopr", arg(&["missing.deep.prop"])),
        ("aopw", "aopw", arg(&["obj.w"])),
        ("acis", "acis", arg(&["document.currentScript", "ads.js"])),
        ("acis_empty", "acis", arg(&["zz", ""])),
        ("timers_timeout", "prevent-setTimeout", arg(&["ads", ""])),
        (
            "timers_timeout_delay",
            "prevent-setTimeout",
            arg(&["ads", "100"]),
        ),
        ("timers_timeout_noargs", "prevent-setTimeout", arg(&[])),
        ("timers_user_numeric", "prevent-setTimeout", arg(&["3000"])),
        ("timers_interval", "prevent-setInterval", arg(&["/track/i"])),
        ("fetch_ads", "prevent-fetch", arg(&["/ads/"])),
        ("fetch_all", "prevent-fetch", arg(&["", "hola"])),
        ("xhr_ads", "prevent-xhr", arg(&["/ads/", "blocked-body"])),
        (
            "prune_basic",
            "json-prune",
            arg(&["ads partner.trackingUrl foo.bar"]),
        ),
        ("prune_array", "json-prune", arg(&["items.-.ad"])),
        ("prune_required", "json-prune", arg(&["a", "req"])),
        ("noeval", "noeval", arg(&[])),
        ("nowebrtc", "nowebrtc", arg(&[])),
        ("window_open", "prevent-window-open", arg(&["/popup/"])),
        ("newtab", "disable-newtab-links", arg(&[])),
        (
            "addEventListener",
            "prevent-addEventListener",
            arg(&["click", "/ads/"]),
        ),
        ("remove_cookie", "remove-cookie", arg(&["/^ad_/"])),
        ("remove_cookie_all", "remove-cookie", arg(&[])),
        ("set_cookie", "set-cookie", arg(&["foo=bar; path=/"])),
    ];

    let mut bundle = String::new();
    for (id, name, args) in &cases {
        let js = scriptlet_js(name, args).unwrap_or_else(|| panic!("scriptlet {name}"));
        let literal = serde_json::to_string(&js).unwrap();
        bundle.push_str(&format!("JS[{:?}] = {};\n", id, literal));
    }

    let dir = std::env::temp_dir().join(format!("kuruf-scriptlet-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bundle_path = dir.join("bundle.js");
    let harness_path = dir.join("harness.js");
    std::fs::write(&bundle_path, &bundle).unwrap();
    std::fs::write(&harness_path, HARNESS).unwrap();
    let output = Command::new("node")
        .arg(&harness_path)
        .arg(&bundle_path)
        .output()
        .expect("ejecutar node");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_file(&harness_path);
    let _ = std::fs::remove_file(&bundle_path);
    let _ = std::fs::remove_dir(&dir);
    assert!(
        output.status.success() && stdout.contains("FAIL=0"),
        "pruebas funcionales de scriptlets fallaron:\nstdout: {stdout}\nstderr: {stderr}"
    );
}
