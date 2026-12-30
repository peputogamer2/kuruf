// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-ffi — ABI C/JSON para incrustar el escudo Kürüf en el fork de Chromium
//!
//! El fork de Chromium (proceso navegador o `network service`) enlaza esta biblioteca
//! (`kuruf_ffi.dll` / `libkuruf_ffi.a`) y llama a [`kuruf_shield_new`],
//! [`kuruf_shield_check`] y [`kuruf_shield_page_injection`]. Todo el intercambio es JSON
//! UTF-8, de modo que el lado C++ no depende de tipos Rust.
//!
//! Ejemplo (C++):
//! ```cpp
//! KurufShield* shield = kuruf_shield_new(config_json.c_str(), lists_json.c_str());
//! char* out = kuruf_shield_check(shield, request_json.c_str());
//! std::string verdict(out);
//! kuruf_string_free(out);
//! ```
//!
//! La API es segura frente a pánicos (`catch_unwind` en cada punto de entrada): un fallo
//! interno devuelve `NULL` o `{"error":"..."}` en lugar de abortar el navegador.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use kuruf_engine::{
    Config, RequestType, Shield, ShieldRequest, ShieldVerdict, VerdictAction,
};
use serde_json::{json, Value};

/// Handle opaco expuesto a C.
pub struct KurufShield {
    shield: Arc<Shield>,
}

const VERSION_C: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

fn to_c_string(s: String) -> *mut c_char {
    // Un String con NUL intermedio no debería ocurrir (JSON lo escapa), pero por si acaso.
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new("{\"error\":\"interior NUL byte\"}")
            .map(|c| c.into_raw())
            .unwrap_or(std::ptr::null_mut()),
    }
}

fn error_json(msg: &str) -> String {
    json!({ "error": msg }).to_string()
}

unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok()
}

/// Parsea la configuración JSON (mismas claves que el TOML de `kuruf-config`).
/// `None`/vacío → `Config::default()`.
pub fn parse_config(config_json: Option<&str>) -> Result<Config, String> {
    match config_json {
        None => Ok(Config::default()),
        Some(s) if s.trim().is_empty() => Ok(Config::default()),
        Some(s) => {
            let mut cfg: Config =
                serde_json::from_str(s).map_err(|e| format!("config JSON inválido: {e}"))?;
            let _ = cfg.validate();
            Ok(cfg)
        }
    }
}

/// Parsea `[{"id":"...","text":"..."}]`.
pub fn parse_lists(lists_json: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let Some(s) = lists_json else {
        return Ok(Vec::new());
    };
    if s.trim().is_empty() {
        return Ok(Vec::new());
    }
    let value: Value =
        serde_json::from_str(s).map_err(|e| format!("lists JSON inválido: {e}"))?;
    let arr = value
        .as_array()
        .ok_or_else(|| "lists JSON debe ser un array".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("lists[{i}].id falta o no es texto"))?;
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("lists[{i}].text falta o no es texto"))?;
        out.push((id.to_string(), text.to_string()));
    }
    Ok(out)
}

fn parse_headers(value: Option<&Value>) -> Result<Vec<(String, String)>, String> {
    let Some(v) = value else {
        return Ok(Vec::new());
    };
    if v.is_null() {
        return Ok(Vec::new());
    }
    if let Some(arr) = v.as_array() {
        let mut out = Vec::with_capacity(arr.len());
        for (i, pair) in arr.iter().enumerate() {
            let p = pair
                .as_array()
                .ok_or_else(|| format!("headers[{i}] debe ser [nombre, valor]"))?;
            if p.len() != 2 {
                return Err(format!("headers[{i}] debe tener exactamente 2 elementos"));
            }
            let name = p[0]
                .as_str()
                .ok_or_else(|| format!("headers[{i}][0] debe ser texto"))?;
            let val = p[1]
                .as_str()
                .ok_or_else(|| format!("headers[{i}][1] debe ser texto"))?;
            out.push((name.to_string(), val.to_string()));
        }
        return Ok(out);
    }
    if let Some(obj) = v.as_object() {
        let mut out = Vec::with_capacity(obj.len());
        for (k, val) in obj {
            let s = val
                .as_str()
                .ok_or_else(|| format!("headers.{k} debe ser texto"))?;
            out.push((k.clone(), s.to_string()));
        }
        return Ok(out);
    }
    Err("headers debe ser un array de pares o un objeto".to_string())
}

/// Parsea el JSON de una petición a [`ShieldRequest`].
pub fn parse_request(request_json: &str) -> Result<ShieldRequest, String> {
    let v: Value =
        serde_json::from_str(request_json).map_err(|e| format!("request JSON inválido: {e}"))?;
    let url = v
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "falta url".to_string())?
        .to_string();
    let document_url = match v.get("document_url") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err("document_url debe ser texto o null".to_string()),
    };
    let request_type = match v.get("request_type").and_then(Value::as_str) {
        Some(s) => RequestType::from_name(s),
        None => RequestType::Other,
    };
    let method = v
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_string();
    let headers = parse_headers(v.get("headers"))?;
    Ok(ShieldRequest {
        url,
        document_url,
        request_type,
        method,
        headers,
    })
}

/// Serializa un veredicto a JSON (siempre válido, también para `Allow`).
pub fn verdict_to_json(verdict: &ShieldVerdict) -> String {
    // Aplanado estable y explícito para C++.
    json!({
        "action": match verdict.action {
            VerdictAction::Allow => "allow",
            VerdictAction::Block => "block",
            VerdictAction::Redirect => "redirect",
        },
        "url": verdict.url,
        "headers": verdict.headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "csp": verdict.csp,
        "redirect": verdict.redirect,
        "matched": verdict.matched,
        "blocked_by": verdict.blocked_by,
        "trusted_site": verdict.trusted_site,
        "changes": verdict.changes,
    })
    .to_string()
}

/// Crea el escudo desde JSON (lista interna incluida si falta).
pub fn create_shield(config_json: Option<&str>, lists_json: Option<&str>) -> Result<KurufShield, String> {
    let cfg = parse_config(config_json)?;
    let lists = parse_lists(lists_json)?;
    let shield = Shield::from_config_with_internal(&cfg, &lists);
    Ok(KurufShield {
        shield: Arc::new(shield),
    })
}

// ---------------------------------------------------------------------------
// Punto de entrada C
// ---------------------------------------------------------------------------

/// Versión de la biblioteca (cadena estática, no liberar).
#[no_mangle]
pub extern "C" fn kuruf_version() -> *const c_char {
    VERSION_C.as_ptr() as *const c_char
}

/// Crea un `KurufShield`. Ver `include/kuruf.h`.
///
/// # Safety
/// `config_json` y `lists_json` deben ser NULL o punteros válidos a cadenas UTF-8
/// terminadas en NUL.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_new(
    config_json: *const c_char,
    lists_json: *const c_char,
) -> *mut KurufShield {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let cfg = cstr_to_str(config_json);
        let lists = cstr_to_str(lists_json);
        match create_shield(cfg, lists) {
            Ok(handle) => Box::into_raw(Box::new(handle)),
            Err(_) => std::ptr::null_mut(),
        }
    }));
    result.unwrap_or(std::ptr::null_mut())
}

/// Libera un `KurufShield`.
///
/// # Safety
/// `shield` debe ser NULL o un puntero devuelto por [`kuruf_shield_new`] aún no liberado.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_free(shield: *mut KurufShield) {
    if shield.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `shield` proviene de `Box::into_raw` en `kuruf_shield_new`.
        unsafe { drop(Box::from_raw(shield)) };
    }));
}

fn with_shield<F>(shield: *mut KurufShield, f: F) -> String
where
    F: FnOnce(&Shield) -> String + std::panic::UnwindSafe,
{
    if shield.is_null() {
        return error_json("handle nulo");
    }
    match catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: el llamador garantiza que `shield` es un handle válido y vivo
        // mientras dure la llamada (contrato de la ABI).
        let handle = unsafe { &*shield };
        f(&handle.shield)
    })) {
        Ok(s) => s,
        Err(_) => error_json("pánico interno"),
    }
}

/// Evalúa una petición (JSON de entrada, JSON de `ShieldVerdict` de salida).
///
/// # Safety
/// `shield` debe ser un handle válido; `request_json` una cadena UTF-8 terminada en NUL.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_check(
    shield: *mut KurufShield,
    request_json: *const c_char,
) -> *mut c_char {
    let out = with_shield(shield, |s| {
        let Some(raw) = cstr_to_str(request_json) else {
            return error_json("request_json nulo o no UTF-8");
        };
        match parse_request(raw) {
            Ok(req) => verdict_to_json(&s.check(&req)),
            Err(e) => error_json(&e),
        }
    });
    to_c_string(out)
}

/// Plan de inyección para una página (JSON de `PageInjection`).
///
/// # Safety
/// `shield` debe ser un handle válido; `page_url` una cadena UTF-8 terminada en NUL.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_page_injection(
    shield: *mut KurufShield,
    page_url: *const c_char,
) -> *mut c_char {
    let out = with_shield(shield, |s| {
        let Some(url) = cstr_to_str(page_url) else {
            return error_json("page_url nulo o no UTF-8");
        };
        let injection = s.page_injection(url);
        serde_json::to_string(&injection).unwrap_or_else(|e| error_json(&e.to_string()))
    });
    to_c_string(out)
}

/// Estadísticas acumuladas (JSON de `ShieldStats`).
///
/// # Safety
/// `shield` debe ser un handle válido.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_stats(shield: *mut KurufShield) -> *mut c_char {
    let out = with_shield(shield, |s| {
        serde_json::to_string(&s.stats()).unwrap_or_else(|e| error_json(&e.to_string()))
    });
    to_c_string(out)
}

/// Reinicia los contadores.
///
/// # Safety
/// `shield` debe ser un handle válido.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_reset_stats(shield: *mut KurufShield) {
    if shield.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `shield` se comprobó no nulo y es un handle válido por contrato.
        unsafe { (&*shield).shield.reset_stats() };
    }));
}

/// Reemplaza la matriz dinámica con reglas "My rules".
///
/// # Safety
/// `shield` debe ser un handle válido; `rules_text` una cadena UTF-8 terminada en NUL.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_set_dynamic_rules(
    shield: *mut KurufShield,
    rules_text: *const c_char,
) -> *mut c_char {
    let out = with_shield(shield, |s| {
        let Some(text) = cstr_to_str(rules_text) else {
            return error_json("rules_text nulo o no UTF-8");
        };
        let results = s.set_dynamic_rules_text(text);
        let items: Vec<Value> = results
            .into_iter()
            .map(|r| match r {
                Ok(rule) => json!({ "ok": true, "rule": rule }),
                Err(e) => json!({ "ok": false, "error": e }),
            })
            .collect();
        json!({ "results": items }).to_string()
    });
    to_c_string(out)
}

/// Reglas dinámicas activas (JSON array).
///
/// # Safety
/// `shield` debe ser un handle válido.
#[no_mangle]
pub unsafe extern "C" fn kuruf_shield_dynamic_rules(shield: *mut KurufShield) -> *mut c_char {
    let out = with_shield(shield, |s| {
        serde_json::to_string(&s.dynamic_rules()).unwrap_or_else(|e| error_json(&e.to_string()))
    });
    to_c_string(out)
}

/// Libera una cadena devuelta por esta ABI.
///
/// # Safety
/// `s` debe ser NULL o una cadena devuelta por las funciones `kuruf_shield_*` / `kuruf_*`
/// y no liberada antes.
#[no_mangle]
pub unsafe extern "C" fn kuruf_string_free(s: *mut c_char) {
    if s.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `s` proviene de `CString::into_raw` en `to_c_string`.
        unsafe { drop(CString::from_raw(s)) };
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn take(ptr: *mut c_char) -> String {
        assert!(!ptr.is_null());
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        kuruf_string_free(ptr);
        s
    }

    #[test]
    fn version_is_exposed() {
        let v = unsafe { CStr::from_ptr(kuruf_version()) }
            .to_str()
            .unwrap();
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn create_check_and_free() {
        unsafe {
            let h = kuruf_shield_new(std::ptr::null(), std::ptr::null());
            assert!(!h.is_null());

            let req = CString::new(
                r#"{"url":"https://www.google-analytics.com/collect?v=1","document_url":"https://example.com/","request_type":"xhr","headers":{"User-Agent":"x"}}"#,
            )
            .unwrap();
            let out = take(kuruf_shield_check(h, req.as_ptr()));
            let v: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(v["action"], "block");
            assert!(v["blocked_by"].is_string());

            let page = CString::new("https://example.com/").unwrap();
            let inj = take(kuruf_shield_page_injection(h, page.as_ptr()));
            let inj_v: Value = serde_json::from_str(&inj).unwrap();
            assert!(inj_v["js"].is_string());

            let stats = take(kuruf_shield_stats(h));
            let stats_v: Value = serde_json::from_str(&stats).unwrap();
            assert_eq!(stats_v["requests_total"], 1);

            let rules = CString::new("ads.example * * block").unwrap();
            let res = take(kuruf_shield_set_dynamic_rules(h, rules.as_ptr()));
            let res_v: Value = serde_json::from_str(&res).unwrap();
            assert_eq!(res_v["results"][0]["ok"], true);

            let dyn_rules = take(kuruf_shield_dynamic_rules(h));
            let dyn_v: Value = serde_json::from_str(&dyn_rules).unwrap();
            assert_eq!(dyn_v.as_array().unwrap().len(), 1);

            kuruf_shield_free(h);
        }
    }

    #[test]
    fn invalid_inputs_return_errors_not_panics() {
        unsafe {
            let h = kuruf_shield_new(std::ptr::null(), std::ptr::null());
            assert!(!h.is_null());
            let bad = CString::new("{no es json").unwrap();
            let out = take(kuruf_shield_check(h, bad.as_ptr()));
            let v: Value = serde_json::from_str(&out).unwrap();
            assert!(v["error"].is_string());
            let null_out = take(kuruf_shield_check(std::ptr::null_mut(), bad.as_ptr()));
            let v2: Value = serde_json::from_str(&null_out).unwrap();
            assert!(v2["error"].is_string());
            kuruf_shield_free(h);

            let bad_cfg = CString::new("{ } trailing").unwrap();
            let h2 = kuruf_shield_new(bad_cfg.as_ptr(), std::ptr::null());
            assert!(h2.is_null());
        }
    }

    #[test]
    fn verdict_json_has_expected_shape() {
        let cfg = Config::default();
        let shield = Shield::from_config_with_internal(&cfg, &[]);
        let req = ShieldRequest::get(
            "https://example.com/?utm_source=x",
            None,
            RequestType::Document,
        );
        let verdict = shield.check(&req);
        let v: Value = serde_json::from_str(&verdict_to_json(&verdict)).unwrap();
        for key in [
            "action",
            "url",
            "headers",
            "csp",
            "redirect",
            "matched",
            "blocked_by",
            "trusted_site",
            "changes",
        ] {
            assert!(v.get(key).is_some(), "falta {key}");
        }
        assert_eq!(v["url"], "https://example.com/");
        assert_eq!(v["action"], "allow");
    }
}
