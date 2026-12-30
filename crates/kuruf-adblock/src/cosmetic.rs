// SPDX-License-Identifier: GPL-3.0-or-later
//! Filtros cosméticos: ocultación CSS, selectores procedurales, scriptlets,
//! filtros HTML y sus excepciones.

use crate::util::{parse_domain_list, DomainList};
use crate::{CosmeticCounts, CosmeticResult, HtmlFilter, ScriptletCall};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Operadores procedurales reconocidos (en minúsculas).
const PROCEDURAL_OPERATORS: &[&str] = &[
    ":has-text(",
    ":contains(",
    ":matches-css(",
    ":matches-css-before(",
    ":matches-css-after(",
    ":matches-attr(",
    ":matches-path(",
    ":min-text-length(",
    ":upward(",
    ":xpath(",
    ":watch-attr(",
    ":remove(",
    ":style(",
    ":others(",
];

/// `true` si el selector contiene algún operador procedural de uBO.
/// `:has(` nativo de CSS **no** cuenta como procedural.
pub(crate) fn is_procedural_selector(selector: &str) -> bool {
    let lower = selector.to_ascii_lowercase();
    PROCEDURAL_OPERATORS.iter().any(|op| lower.contains(op))
}

/// Parseo del contenido de `+js(...)`: nombre y argumentos separados por coma,
/// respetando `\,` y `\\`. El nombre pierde el sufijo `.js` final. `raw` es el
/// texto exacto dentro de `+js(...)`.
pub(crate) fn parse_scriptlet_call(inner: &str) -> Option<ScriptletCall> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(',') => cur.push(','),
                Some('\\') => cur.push('\\'),
                Some(other) => {
                    cur.push('\\');
                    cur.push(other);
                }
                None => cur.push('\\'),
            },
            ',' => tokens.push(std::mem::take(&mut cur)),
            other => cur.push(other),
        }
    }
    tokens.push(cur);
    let first = tokens.first()?;
    let name_raw = first.trim();
    if name_raw.is_empty() {
        return None;
    }
    let name = name_raw
        .strip_suffix(".js")
        .unwrap_or(name_raw)
        .trim()
        .to_string();
    if name.is_empty() {
        return None;
    }
    let args = tokens[1..].iter().map(|t| t.trim().to_string()).collect();
    Some(ScriptletCall {
        name,
        args,
        raw: inner.to_string(),
    })
}

/// Tipo de regla cosmética (no excepción).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CosmeticKind {
    /// Selector plano que se oculta con CSS.
    Hide(String),
    /// Selector con operadores procedurales.
    Procedural(String),
    /// Llamada `+js(...)`.
    Scriptlet(ScriptletCall),
    /// Filtro HTML `##^selector`.
    Html(String),
}

/// Regla cosmética ya parseada.
#[derive(Clone, Debug)]
pub(crate) struct CosmeticRule {
    pub list_id: Arc<str>,
    pub order: u32,
    pub raw: String,
    pub domains: DomainList,
    /// `true` si tiene dominios positivos (regla específica de dominio).
    pub specific: bool,
    pub kind: CosmeticKind,
}

/// Excepción cosmética `#@#`.
#[derive(Clone, Debug)]
pub(crate) enum CosmeticExceptionKind {
    Selector(String),
    Scriptlet(ScriptletCall),
}

/// Regla de excepción cosmética ya parseada.
#[derive(Clone, Debug)]
pub(crate) struct CosmeticExceptionRule {
    pub list_id: Arc<str>,
    pub order: u32,
    pub domains: DomainList,
    pub specific: bool,
    pub kind: CosmeticExceptionKind,
}

/// Resultado de parsear una línea cosmética.
pub(crate) enum CosmeticParse {
    Rule(CosmeticRule),
    Exception(CosmeticExceptionRule),
    Unsupported,
    BadFilter,
}

/// Devuelve `true` si `selector` es seguro para incrustar en una regla CSS
/// (se descartan selectores con llaves u otros caracteres que romperían el CSS).
fn selector_is_css_safe(selector: &str) -> bool {
    !selector.is_empty()
        && !selector.contains('{')
        && !selector.contains('}')
        && !selector.contains('\0')
}

/// Parsea una línea cosmética (el marcador ya fue localizado en `line`).
pub(crate) fn parse_cosmetic_line(
    line: &str,
    list_id: &str,
    order: u32,
    marker_idx: usize,
    marker: &str,
) -> CosmeticParse {
    let domain_part = &line[..marker_idx];
    let rest = &line[marker_idx + marker.len()..];
    let raw = line.trim().to_string();

    if marker == "#$#" || marker == "#%#" || marker == "#@?#" {
        return CosmeticParse::Unsupported;
    }

    let domains = parse_domain_list(domain_part, ',');
    let specific = !domains.positives.is_empty() && !domains.wildcard;

    if marker == "#@#" {
        let body = rest.trim();
        if body.is_empty() {
            return CosmeticParse::BadFilter;
        }
        if body.starts_with("+js(") {
            let inner = body.strip_prefix("+js(").and_then(|s| s.strip_suffix(')'));
            let call = match inner.and_then(parse_scriptlet_call) {
                Some(c) => c,
                None => return CosmeticParse::BadFilter,
            };
            return CosmeticParse::Exception(CosmeticExceptionRule {
                list_id: Arc::from(list_id),
                order,
                domains,
                specific,
                kind: CosmeticExceptionKind::Scriptlet(call),
            });
        }
        return CosmeticParse::Exception(CosmeticExceptionRule {
            list_id: Arc::from(list_id),
            order,
            domains,
            specific,
            kind: CosmeticExceptionKind::Selector(body.to_string()),
        });
    }

    if marker == "#?#" {
        let selector = rest.trim();
        if selector.is_empty() {
            return CosmeticParse::BadFilter;
        }
        return CosmeticParse::Rule(CosmeticRule {
            list_id: Arc::from(list_id),
            order,
            raw,
            domains,
            specific,
            kind: CosmeticKind::Procedural(selector.to_string()),
        });
    }

    // marker == "##"
    if let Some(after_caret) = rest.strip_prefix('^') {
        let selector = after_caret.trim();
        if selector.is_empty() {
            return CosmeticParse::BadFilter;
        }
        return CosmeticParse::Rule(CosmeticRule {
            list_id: Arc::from(list_id),
            order,
            raw,
            domains,
            specific,
            kind: CosmeticKind::Html(selector.to_string()),
        });
    }
    if rest.starts_with("+js(") {
        let body = rest.trim();
        let inner = body.strip_prefix("+js(").and_then(|s| s.strip_suffix(')'));
        let call = match inner.and_then(parse_scriptlet_call) {
            Some(c) => c,
            None => return CosmeticParse::BadFilter,
        };
        return CosmeticParse::Rule(CosmeticRule {
            list_id: Arc::from(list_id),
            order,
            raw,
            domains,
            specific,
            kind: CosmeticKind::Scriptlet(call),
        });
    }
    let selector = rest.trim();
    if selector.is_empty() {
        return CosmeticParse::BadFilter;
    }
    let kind = if is_procedural_selector(selector) {
        CosmeticKind::Procedural(selector.to_string())
    } else {
        CosmeticKind::Hide(selector.to_string())
    };
    CosmeticParse::Rule(CosmeticRule {
        list_id: Arc::from(list_id),
        order,
        raw,
        domains,
        specific,
        kind,
    })
}

/// Índice de reglas y excepciones cosméticas activas.
#[derive(Default)]
pub(crate) struct CosmeticIndex {
    generic_rules: Vec<Arc<CosmeticRule>>,
    specific_rules: HashMap<String, Vec<Arc<CosmeticRule>>>,
    generic_exceptions: Vec<Arc<CosmeticExceptionRule>>,
    specific_exceptions: HashMap<String, Vec<Arc<CosmeticExceptionRule>>>,
}

impl CosmeticIndex {
    /// Construye el índice a partir de las reglas activas (ya sin badfilter ni
    /// filtros deshabilitados).
    pub fn build(
        rules: Vec<Arc<CosmeticRule>>,
        exceptions: Vec<Arc<CosmeticExceptionRule>>,
    ) -> Self {
        let mut idx = CosmeticIndex::default();
        for rule in rules {
            if rule.specific {
                for d in &rule.domains.positives {
                    idx.specific_rules
                        .entry(d.clone())
                        .or_default()
                        .push(rule.clone());
                }
            } else {
                idx.generic_rules.push(rule);
            }
        }
        for ex in exceptions {
            if ex.specific {
                for d in &ex.domains.positives {
                    idx.specific_exceptions
                        .entry(d.clone())
                        .or_default()
                        .push(ex.clone());
                }
            } else {
                idx.generic_exceptions.push(ex);
            }
        }
        idx
    }

    /// Reglas activas para `host` (ordenadas por `(list_id, order)`).
    fn rules_for_host(
        &self,
        host: &str,
        include_generic: bool,
        include_specific: bool,
    ) -> Vec<Arc<CosmeticRule>> {
        let mut out: Vec<Arc<CosmeticRule>> = Vec::new();
        if include_generic {
            for rule in &self.generic_rules {
                if rule.domains.allows(host) {
                    out.push(rule.clone());
                }
            }
        }
        if include_specific {
            let mut suffix = host;
            loop {
                if let Some(list) = self.specific_rules.get(suffix) {
                    for rule in list {
                        if rule.domains.allows(host) {
                            out.push(rule.clone());
                        }
                    }
                }
                match suffix.split_once('.') {
                    Some((_, rest)) if !rest.is_empty() => suffix = rest,
                    _ => break,
                }
            }
        }
        out.sort_by(|a, b| (a.list_id.as_ref(), a.order).cmp(&(b.list_id.as_ref(), b.order)));
        out.dedup_by(|a, b| Arc::ptr_eq(a, b));
        out
    }

    /// Excepciones activas para `host` (ordenadas por `(list_id, order)`).
    fn exceptions_for_host(&self, host: &str) -> Vec<Arc<CosmeticExceptionRule>> {
        let mut out: Vec<Arc<CosmeticExceptionRule>> = Vec::new();
        for ex in &self.generic_exceptions {
            if ex.domains.allows(host) {
                out.push(ex.clone());
            }
        }
        let mut suffix = host;
        loop {
            if let Some(list) = self.specific_exceptions.get(suffix) {
                for ex in list {
                    if ex.domains.allows(host) {
                        out.push(ex.clone());
                    }
                }
            }
            match suffix.split_once('.') {
                Some((_, rest)) if !rest.is_empty() => suffix = rest,
                _ => break,
            }
        }
        out.sort_by(|a, b| (a.list_id.as_ref(), a.order).cmp(&(b.list_id.as_ref(), b.order)));
        out.dedup_by(|a, b| Arc::ptr_eq(a, b));
        out
    }

    /// Evalúa la cosmética para una página. `host` es el host en minúsculas
    /// (cadena vacía si la URL no tiene host).
    pub fn evaluate(
        &self,
        host: &str,
        trusted: bool,
        elemhide: bool,
        generichide: bool,
        specifichide: bool,
    ) -> CosmeticResult {
        let mut result = CosmeticResult {
            elemhide,
            generichide,
            specifichide,
            ..CosmeticResult::default()
        };
        if trusted {
            // Sitio de confianza (@@...$document): sin cosmética ni scriptlets.
            return result;
        }
        if elemhide {
            // @@...$elemhide: vacío total (sin hide, procedural, scriptlets ni html).
            return result;
        }

        let include_generic = !generichide;
        let include_specific = !specifichide;
        let rules = self.rules_for_host(host, include_generic, include_specific);
        let exceptions = self.exceptions_for_host(host);

        let mut selector_exceptions: HashSet<&str> = HashSet::new();
        let mut scriptlet_exceptions: HashSet<(String, Vec<String>)> = HashSet::new();
        for ex in &exceptions {
            match &ex.kind {
                CosmeticExceptionKind::Selector(sel) => {
                    selector_exceptions.insert(sel.as_str());
                }
                CosmeticExceptionKind::Scriptlet(call) => {
                    scriptlet_exceptions.insert(scriptlet_exception_key(call));
                }
            }
        }

        let mut hide_selectors: Vec<String> = Vec::new();
        let mut procedural_selectors: Vec<String> = Vec::new();
        let mut html_filters: Vec<HtmlFilter> = Vec::new();
        let mut scriptlets: Vec<ScriptletCall> = Vec::new();
        let mut unknown_scriptlets: Vec<ScriptletCall> = Vec::new();
        let mut seen_hide: HashSet<String> = HashSet::new();
        let mut seen_procedural: HashSet<String> = HashSet::new();
        let mut seen_scriptlets: HashSet<(String, Vec<String>)> = HashSet::new();
        let mut seen_html: HashSet<(String, bool)> = HashSet::new();
        let mut exceptions_applied = 0usize;
        let mut js_parts: Vec<String> = Vec::new();

        for rule in &rules {
            match &rule.kind {
                CosmeticKind::Hide(selector) => {
                    if selector_exceptions.contains(selector.as_str()) {
                        exceptions_applied += 1;
                        continue;
                    }
                    if !selector_is_css_safe(selector) {
                        continue;
                    }
                    if seen_hide.insert(selector.clone()) {
                        hide_selectors.push(selector.clone());
                    }
                }
                CosmeticKind::Procedural(selector) => {
                    if selector_exceptions.contains(selector.as_str()) {
                        exceptions_applied += 1;
                        continue;
                    }
                    if seen_procedural.insert(selector.clone()) {
                        procedural_selectors.push(selector.clone());
                    }
                }
                CosmeticKind::Html(selector) => {
                    let key = (selector.clone(), rule.specific);
                    if seen_html.insert(key) {
                        html_filters.push(HtmlFilter {
                            selector: selector.clone(),
                            raw: rule.raw.clone(),
                            specific: rule.specific,
                        });
                    }
                }
                CosmeticKind::Scriptlet(call) => {
                    let key = scriptlet_exception_key(call);
                    if scriptlet_exceptions.contains(&key) {
                        exceptions_applied += 1;
                        continue;
                    }
                    if !seen_scriptlets.insert(key.clone()) {
                        continue;
                    }
                    match kuruf_resources::scriptlet_js(&call.name, &call.args) {
                        Some(js) => {
                            scriptlets.push(call.clone());
                            js_parts.push(js);
                        }
                        None => {
                            unknown_scriptlets.push(call.clone());
                        }
                    }
                }
            }
        }

        // CSS listo para inyectar.
        let css = if hide_selectors.is_empty() {
            String::new()
        } else {
            format!(
                "{} {{ display: none !important; }}",
                hide_selectors.join(", ")
            )
        };

        // JS: runtime procedural (si hay procedurales) + scriptlets resueltos.
        let mut js = String::new();
        if !procedural_selectors.is_empty() {
            js.push_str(&build_runtime_js(&procedural_selectors));
            js.push('\n');
        }
        js.push_str(&js_parts.join("\n"));

        let counts = CosmeticCounts {
            hide: hide_selectors.len(),
            procedural: procedural_selectors.len(),
            scriptlets: scriptlets.len(),
            html: html_filters.len(),
            exceptions_applied,
        };

        result.hide_selectors = hide_selectors;
        result.css = css;
        result.procedural_selectors = procedural_selectors;
        result.js = js;
        result.scriptlets = scriptlets;
        result.unknown_scriptlets = unknown_scriptlets;
        result.html_filters = html_filters;
        result.counts = counts;
        result
    }
}

/// Clave de comparación de un scriptlet: nombre canónico si existe en
/// `kuruf-resources` (o el literal si no) + argumentos exactos.
fn scriptlet_exception_key(call: &ScriptletCall) -> (String, Vec<String>) {
    let name = kuruf_resources::canonical_scriptlet(&call.name)
        .map(|c| c.to_string())
        .unwrap_or_else(|| call.name.clone());
    (name, call.args.clone())
}

/// JS del runtime procedural con los selectores incrustados de forma segura.
pub(crate) fn build_runtime_js(selectors: &[String]) -> String {
    const TEMPLATE: &str = include_str!("cosmetic_runtime.js");
    const PLACEHOLDER: &str = "var SELECTORS = /*__KURUF_SELECTORS__*/[];";
    let json = serde_json::to_string(selectors).unwrap_or_else(|_| String::from("[]"));
    let mut safe = String::with_capacity(json.len() + 8);
    for ch in json.chars() {
        match ch {
            '<' => safe.push_str("\\u003c"),
            '>' => safe.push_str("\\u003e"),
            '&' => safe.push_str("\\u0026"),
            '\u{2028}' => safe.push_str("\\u2028"),
            '\u{2029}' => safe.push_str("\\u2029"),
            other => safe.push(other),
        }
    }
    if let Some(pos) = TEMPLATE.find(PLACEHOLDER) {
        let mut out = String::with_capacity(TEMPLATE.len() + safe.len());
        out.push_str(&TEMPLATE[..pos]);
        out.push_str("var SELECTORS = ");
        out.push_str(&safe);
        out.push(';');
        out.push_str(&TEMPLATE[pos + PLACEHOLDER.len()..]);
        out
    } else {
        format!(
            "{}\n(function(){{try{{var SELECTORS={};}}catch(e){{}}}})();",
            TEMPLATE, safe
        )
    }
}
