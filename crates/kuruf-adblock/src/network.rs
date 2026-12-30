// SPDX-License-Identifier: GPL-3.0-or-later
//! Índice por 4-gramas y evaluación de red (precedencia, CSP, removeparam,
//! redirecciones, flags de página y matriz dinámica).

use crate::dynamic::{DynamicAction, DynamicMatrix, DynamicType};
use crate::parser::NetworkFilter;
use crate::pattern::url_grams;
use crate::util::{host_of, registrable_domain};
use crate::{
    MatchedFilter, MatchKind, NetworkDecision, RemoveParam, Request, RequestType,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Índice de filtros de red por 4-grama.
///
/// Cada filtro se indexa bajo un único 4-grama (el menos frecuente de su
/// patrón según el corpus cargado), de modo que una consulta sólo visita los
/// cubos de los 4-gramas presentes en la URL. Los filtros regex y los que no
/// tienen ningún 4-grama literal (patrones cortos o sólo comodines) van al
/// cubo `fallback`, que se recorre siempre.
#[derive(Default)]
pub(crate) struct TokenIndex {
    buckets: HashMap<u32, Vec<Arc<NetworkFilter>>>,
    fallback: Vec<Arc<NetworkFilter>>,
}

fn sort_key(a: &NetworkFilter, b: &NetworkFilter) -> std::cmp::Ordering {
    (a.list_id.as_ref(), a.order).cmp(&(b.list_id.as_ref(), b.order))
}

impl TokenIndex {
    /// Construye el índice a partir de los filtros activos.
    pub fn build(filters: Vec<Arc<NetworkFilter>>) -> Self {
        let mut freq: HashMap<u32, u32> = HashMap::new();
        for f in &filters {
            for g in &f.grams {
                *freq.entry(*g).or_insert(0) += 1;
            }
        }
        let mut buckets: HashMap<u32, Vec<Arc<NetworkFilter>>> = HashMap::new();
        let mut fallback: Vec<Arc<NetworkFilter>> = Vec::new();
        for f in filters {
            if f.grams.is_empty() {
                fallback.push(f);
                continue;
            }
            let mut best = f.grams[0];
            let mut best_count = freq.get(&best).copied().unwrap_or(u32::MAX);
            for g in &f.grams[1..] {
                let c = freq.get(g).copied().unwrap_or(u32::MAX);
                if c < best_count {
                    best = *g;
                    best_count = c;
                }
            }
            buckets.entry(best).or_default().push(f);
        }
        for v in buckets.values_mut() {
            v.sort_by(|a, b| sort_key(a, b));
        }
        fallback.sort_by(|a, b| sort_key(a, b));
        TokenIndex { buckets, fallback }
    }

    /// Devuelve los filtros candidatos para `url`, ordenados de forma determinista.
    pub fn lookup(&self, url: &str) -> Vec<Arc<NetworkFilter>> {
        let mut out: Vec<Arc<NetworkFilter>> = Vec::new();
        for g in url_grams(url) {
            if let Some(bucket) = self.buckets.get(&g) {
                out.extend(bucket.iter().cloned());
            }
        }
        out.extend(self.fallback.iter().cloned());
        out.sort_by(|a, b| sort_key(a, b));
        out
    }
}

/// Flags de página derivados de las excepciones especiales (`$document`,
/// `$elemhide`, `$generichide`, `$specifichide`, `$genericblock`) evaluadas
/// como una petición `Document` con `url = document_url`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageFlags {
    pub trusted: bool,
    pub elemhide: bool,
    pub generichide: bool,
    pub specifichide: bool,
    pub genericblock: bool,
}

/// Evalúa las excepciones especiales para la página `page_url`.
/// Devuelve los flags y los filtros que casaron (para incluirlos en `matched`).
pub(crate) fn page_special_matches(
    special_index: &TokenIndex,
    page_url: &str,
) -> (PageFlags, Vec<Arc<NetworkFilter>>) {
    let mut flags = PageFlags::default();
    let mut matched = Vec::new();
    if page_url.is_empty() {
        return (flags, matched);
    }
    let page_host = host_of(page_url);
    for f in special_index.lookup(page_url) {
        if !f.page_special {
            continue;
        }
        if f.matches_request(
            page_url,
            page_host.as_deref(),
            page_host.as_deref(),
            RequestType::Document,
            false,
        ) {
            flags.trusted |= f.document;
            flags.elemhide |= f.elemhide;
            flags.generichide |= f.generichide;
            flags.specifichide |= f.specifichide;
            flags.genericblock |= f.genericblock;
            matched.push(f);
        }
    }
    (flags, matched)
}

/// `true` si la petición es de tercera parte según el dominio registrable.
fn compute_third_party(req_host: Option<&str>, doc_host: Option<&str>) -> bool {
    match (req_host, doc_host) {
        (Some(r), Some(d)) => registrable_domain(r) != registrable_domain(d),
        _ => false,
    }
}

fn removeparam_raw(spec: &crate::parser::RemoveParamSpec) -> String {
    match &spec.pattern {
        None => String::new(),
        Some(p) if spec.is_regex => format!("/{p}/"),
        Some(p) => p.clone(),
    }
}

fn matched_of(f: &NetworkFilter, kind: MatchKind) -> MatchedFilter {
    MatchedFilter {
        list_id: f.list_id.to_string(),
        text: f.text.clone(),
        kind,
    }
}

fn dynamic_matched(rule: &crate::dynamic::DynamicRule, kind: MatchKind) -> MatchedFilter {
    MatchedFilter {
        list_id: "dynamic".to_string(),
        text: rule.to_string(),
        kind,
    }
}

/// Evalúa una petición de red contra el índice principal, el de excepciones de
/// página y la matriz dinámica.
pub(crate) fn check_network_impl(
    main_index: &TokenIndex,
    special_index: &TokenIndex,
    dynamic: &DynamicMatrix,
    req: &Request<'_>,
) -> NetworkDecision {
    let mut dec = NetworkDecision::default();

    // 1. Excepciones especiales de página (evaluadas con la URL del documento).
    let page_url = req.document_url.unwrap_or(req.url);
    let (flags, page_matched) = page_special_matches(special_index, page_url);
    dec.elemhide = flags.elemhide;
    dec.generichide = flags.generichide;
    dec.specifichide = flags.specifichide;

    if flags.trusted {
        dec.trusted_site = true;
        dec.matched = page_matched
            .iter()
            .map(|f| matched_of(f, MatchKind::Allow))
            .collect();
        return dec;
    }

    // 2. Candidatos para la URL de la petición.
    let req_host = host_of(req.url);
    let doc_host = req.document_url.and_then(host_of);
    let third_party = compute_third_party(req_host.as_deref(), doc_host.as_deref());
    let is_document_like = matches!(
        req.request_type,
        RequestType::Document | RequestType::Subdocument
    );

    let mut blocks: Vec<Arc<NetworkFilter>> = Vec::new();
    let mut allows: Vec<Arc<NetworkFilter>> = Vec::new();
    let mut redirect_rules: Vec<Arc<NetworkFilter>> = Vec::new();
    let mut csp_values: Vec<String> = Vec::new();
    let mut csp_blanket_exception = false;
    let mut csp_value_exceptions: Vec<String> = Vec::new();
    let mut remove_rules: Vec<RemoveParam> = Vec::new();
    let mut matched: Vec<MatchedFilter> = Vec::new();

    for f in main_index.lookup(req.url) {
        if f.badfilter {
            continue;
        }
        // Una excepción de página sólo participa en el índice principal si
        // además aporta `$csp` o `$removeparam`; sus banderas de página ya se
        // evaluaron arriba con la URL del documento.
        if f.page_special && f.csp.is_none() && f.removeparam.is_none() {
            continue;
        }
        if !f.matches_request(
            req.url,
            req_host.as_deref(),
            doc_host.as_deref(),
            req.request_type,
            third_party,
        ) {
            continue;
        }

        if f.exception {
            if f.normal_allow {
                allows.push(f.clone());
                matched.push(matched_of(&f, MatchKind::Allow));
            }
            if is_document_like {
                if let Some(csp) = &f.csp {
                    if csp.is_empty() {
                        csp_blanket_exception = true;
                    } else {
                        csp_value_exceptions.push(csp.clone());
                    }
                    matched.push(matched_of(&f, MatchKind::Allow));
                }
            }
            if let Some(spec) = &f.removeparam {
                remove_rules.push(RemoveParam {
                    pattern: spec.pattern.clone(),
                    is_regex: spec.is_regex,
                    except: true,
                    raw: removeparam_raw(spec),
                });
                matched.push(matched_of(&f, MatchKind::Allow));
            }
        } else {
            if f.blocking {
                if !(flags.genericblock && f.is_generic_block) {
                    let kind = if f.redirect.is_some() {
                        MatchKind::Redirect
                    } else {
                        MatchKind::Block
                    };
                    matched.push(matched_of(&f, kind));
                    blocks.push(f.clone());
                }
            }
            if f.redirect_rule_only {
                redirect_rules.push(f.clone());
            }
            if is_document_like {
                if let Some(csp) = &f.csp {
                    if !csp.is_empty() {
                        csp_values.push(csp.clone());
                        matched.push(matched_of(&f, MatchKind::Csp));
                    }
                }
            }
            if let Some(spec) = &f.removeparam {
                remove_rules.push(RemoveParam {
                    pattern: spec.pattern.clone(),
                    is_regex: spec.is_regex,
                    except: false,
                    raw: removeparam_raw(spec),
                });
                matched.push(matched_of(&f, MatchKind::RemoveParam));
            }
        }
    }

    // 3. CSP acumulado y excepciones.
    let mut csp: Vec<String> = if csp_blanket_exception {
        Vec::new()
    } else {
        csp_values
            .into_iter()
            .filter(|v| !csp_value_exceptions.iter().any(|e| e == v))
            .collect()
    };
    dec.remove_params = remove_rules;

    // 4. Excepciones de página en `matched` (después de los filtros de la URL).
    for f in &page_matched {
        matched.push(matched_of(f, MatchKind::Allow));
    }

    // 5. Precedencia estática.
    let has_important_allow = allows.iter().any(|f| f.important);
    let has_important_block = blocks.iter().any(|f| f.important);
    let (mut blocked, mut allowed) = if has_important_allow {
        (false, true)
    } else if has_important_block {
        (true, false)
    } else if !blocks.is_empty() {
        if allows.is_empty() {
            (true, false)
        } else {
            (false, true)
        }
    } else {
        (false, !allows.is_empty())
    };

    // 6. Matriz dinámica.
    let dynamic_kind = DynamicType::from_request_type(req.request_type);
    let source = doc_host.as_deref().unwrap_or("");
    let dest = req_host.as_deref().unwrap_or("");
    if let Some(winner) = dynamic.winning_rule(source, dest, dynamic_kind) {
        match winner.action {
            DynamicAction::Allow => {
                allowed = true;
                blocked = false;
                csp = Vec::new();
                dec.remove_params.clear();
                matched.push(dynamic_matched(&winner, MatchKind::DynamicAllow));
            }
            DynamicAction::Block => {
                blocked = true;
                allowed = false;
                matched.push(dynamic_matched(&winner, MatchKind::DynamicBlock));
            }
            DynamicAction::Noop => {}
        }
    }

    // 7. Redirección: sólo si la petición queda bloqueada. Gana el token de un
    //    filtro `$redirect`; si no, el de un `$redirect-rule`.
    let mut redirect: Option<String> = None;
    if blocked {
        for b in &blocks {
            if let Some(token) = &b.redirect {
                redirect = Some(token.clone());
                break;
            }
        }
        if redirect.is_none() {
            for r in &redirect_rules {
                if let Some(token) = &r.redirect_rule {
                    redirect = Some(token.clone());
                    break;
                }
            }
        }
        // Los `$redirect-rule` aplicables se documentan en `matched` cuando la
        // petición acaba bloqueada (son los que aportan el recurso).
        let mut rule_entries: Vec<MatchedFilter> = redirect_rules
            .iter()
            .map(|f| matched_of(f, MatchKind::Redirect))
            .collect();
        matched.append(&mut rule_entries);
    }

    dec.blocked = blocked;
    dec.allowed = allowed;
    dec.redirect = redirect;
    dec.csp = std::mem::take(&mut csp);
    dec.matched = matched;
    dec
}
