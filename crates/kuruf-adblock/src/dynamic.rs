// SPDX-License-Identifier: GPL-3.0-or-later
//! Matriz dinámica de filtrado ("My rules" de uBlock Origin).
//!
//! Cada celda `(from, to, tipo)` guarda una única acción (`allow`, `block` o
//! `noop`). El texto de las reglas usa el formato
//! `[from=]<origen> [to=]<destino> <tipo> <acción>`, con `*` como comodín.

use crate::util::host_matches;
use crate::RequestType;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// Tipo de recurso de una regla dinámica.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DynamicType {
    /// Imágenes.
    Image,
    /// Vídeo y audio.
    Media,
    /// Hojas de estilo.
    Stylesheet,
    /// Scripts.
    Script,
    /// XHR, fetch y ping/beacon.
    Xhr,
    /// Documentos y subdocumentos (frames).
    Frame,
    /// Fuentes, websockets y otros.
    Other,
    /// Cualquier tipo (solo como tipo de regla).
    All,
}

impl DynamicType {
    /// Mapea un [`RequestType`] al tipo dinámico correspondiente.
    ///
    /// `Document`/`Subdocument` → `Frame`; `Font`/`Websocket`/`Other` → `Other`;
    /// `Ping` → `Xhr`.
    pub fn from_request_type(t: RequestType) -> DynamicType {
        match t {
            RequestType::Document | RequestType::Subdocument => DynamicType::Frame,
            RequestType::Stylesheet => DynamicType::Stylesheet,
            RequestType::Script => DynamicType::Script,
            RequestType::Image => DynamicType::Image,
            RequestType::Media => DynamicType::Media,
            RequestType::Xhr | RequestType::Ping => DynamicType::Xhr,
            RequestType::Font | RequestType::Websocket | RequestType::Other => DynamicType::Other,
        }
    }

    /// Representación textual (`image`, `media`, ..., `*` para `All`).
    pub fn as_str(&self) -> &'static str {
        match self {
            DynamicType::Image => "image",
            DynamicType::Media => "media",
            DynamicType::Stylesheet => "stylesheet",
            DynamicType::Script => "script",
            DynamicType::Xhr => "xhr",
            DynamicType::Frame => "frame",
            DynamicType::Other => "other",
            DynamicType::All => "*",
        }
    }

    fn parse(token: &str) -> Option<DynamicType> {
        match token.to_ascii_lowercase().as_str() {
            "*" | "all" => Some(DynamicType::All),
            "image" => Some(DynamicType::Image),
            "media" => Some(DynamicType::Media),
            "stylesheet" | "css" => Some(DynamicType::Stylesheet),
            "script" => Some(DynamicType::Script),
            "xhr" | "xmlhttprequest" => Some(DynamicType::Xhr),
            "frame" | "subdocument" => Some(DynamicType::Frame),
            "other" => Some(DynamicType::Other),
            _ => None,
        }
    }
}

impl fmt::Display for DynamicType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Acción de una celda de la matriz dinámica.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DynamicAction {
    /// Permite la petición (anula bloqueos estáticos).
    Allow,
    /// Bloquea la petición.
    Block,
    /// No hace nada; solo documenta la celda.
    Noop,
}

impl DynamicAction {
    /// Representación textual (`allow`, `block`, `noop`).
    pub fn as_str(&self) -> &'static str {
        match self {
            DynamicAction::Allow => "allow",
            DynamicAction::Block => "block",
            DynamicAction::Noop => "noop",
        }
    }

    /// `true` para `Allow` y `Block` (acciones efectivas), `false` para `Noop`.
    pub fn is_effective(&self) -> bool {
        !matches!(self, DynamicAction::Noop)
    }

    fn parse(token: &str) -> Option<DynamicAction> {
        match token.to_ascii_lowercase().as_str() {
            "allow" => Some(DynamicAction::Allow),
            "block" => Some(DynamicAction::Block),
            "noop" => Some(DynamicAction::Noop),
            _ => None,
        }
    }

    fn rank(self) -> u8 {
        match self {
            DynamicAction::Allow => 2,
            DynamicAction::Block => 1,
            DynamicAction::Noop => 0,
        }
    }
}

impl fmt::Display for DynamicAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Regla de la matriz dinámica.
///
/// `from`/`to` son dominios (coinciden con el dominio y sus subdominios);
/// `None` equivale a `*` (cualquiera).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DynamicRule {
    /// Dominio de origen (documento que inicia la petición); `None` = cualquiera.
    pub from: Option<String>,
    /// Dominio de destino (host de la petición); `None` = cualquiera.
    pub to: Option<String>,
    /// Tipo de recurso afectado.
    pub kind: DynamicType,
    /// Acción de la celda.
    pub action: DynamicAction,
}

impl fmt::Display for DynamicRule {
    /// Formato `from to type action`, con `*` cuando `from`/`to` son `None`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {} {}",
            self.from.as_deref().unwrap_or("*"),
            self.to.as_deref().unwrap_or("*"),
            self.kind.as_str(),
            self.action.as_str()
        )
    }
}

impl FromStr for DynamicRule {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_dynamic_line(s)
    }
}

/// Normaliza un dominio de regla dinámica: minúsculas, sin punto final.
fn normalize_rule_domain(domain: &str) -> String {
    domain.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn parse_dynamic_host(token: &str, prefix: &str) -> Result<Option<String>, String> {
    let lower = token.trim().to_ascii_lowercase();
    let value = match lower.strip_prefix(prefix) {
        Some(rest) => rest,
        None => lower.as_str(),
    };
    let value = value.trim();
    if value == "*" {
        return Ok(None);
    }
    if value.is_empty() {
        return Err(format!("dominio vacío en la regla dinámica: {token:?}"));
    }
    if value.contains('/') || value.contains('=') || value.contains('*') || value.contains('|') {
        return Err(format!("dominio inválido en la regla dinámica: {token:?}"));
    }
    let normalized = normalize_rule_domain(value);
    if normalized.is_empty() {
        return Err(format!("dominio inválido en la regla dinámica: {token:?}"));
    }
    Ok(Some(normalized))
}

/// Parsea una línea de regla dinámica (sin comentarios ni líneas vacías).
pub(crate) fn parse_dynamic_line(line: &str) -> Result<DynamicRule, String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() != 4 {
        return Err(format!(
            "se esperaban 4 tokens (origen destino tipo acción) y hay {}: {line:?}",
            tokens.len()
        ));
    }
    let from = parse_dynamic_host(tokens[0], "from=")?;
    let to = parse_dynamic_host(tokens[1], "to=")?;
    let kind = DynamicType::parse(tokens[2])
        .ok_or_else(|| format!("tipo dinámico desconocido: {:?}", tokens[2]))?;
    let action = DynamicAction::parse(tokens[3])
        .ok_or_else(|| format!("acción dinámica desconocida: {:?}", tokens[3]))?;
    Ok(DynamicRule {
        from,
        to,
        kind,
        action,
    })
}

/// Clave de celda: `(from, to, tipo)` normalizados (sin la acción).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DynamicKey {
    from: Option<String>,
    to: Option<String>,
    kind: DynamicType,
}

impl DynamicKey {
    fn from_rule(rule: &DynamicRule) -> Self {
        DynamicKey {
            from: rule
                .from
                .as_deref()
                .map(normalize_rule_domain)
                .filter(|d| !d.is_empty()),
            to: rule
                .to
                .as_deref()
                .map(normalize_rule_domain)
                .filter(|d| !d.is_empty()),
            kind: rule.kind,
        }
    }
}

/// Matriz dinámica: celdas `(from, to, tipo)` → acción.
#[derive(Clone, Debug, Default)]
pub struct DynamicMatrix {
    cells: HashMap<DynamicKey, DynamicAction>,
}

fn label_count(domain: &str) -> usize {
    domain.split('.').filter(|l| !l.is_empty()).count()
}

/// Normaliza un host para consultas de la matriz: minúsculas, sin puerto ni
/// punto final. No altera dominios con corchetes IPv6.
fn normalize_query_host(host: &str) -> String {
    let mut h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if let Some(stripped) = h.strip_prefix('[') {
        // IPv6 con corchetes: se conserva tal cual (sin minúsculas adicionales).
        return stripped.trim_end_matches(']').to_string();
    }
    if let Some(pos) = h.rfind(':') {
        // Sólo se quita como puerto si lo que sigue son dígitos.
        if pos > 0 && h[pos + 1..].bytes().all(|b| b.is_ascii_digit()) {
            h.truncate(pos);
        }
    }
    h
}

impl DynamicMatrix {
    /// Crea una matriz vacía.
    pub fn new() -> Self {
        DynamicMatrix {
            cells: HashMap::new(),
        }
    }

    /// Fija la acción de la celda `(from, to, kind)` y devuelve la acción previa.
    pub fn set(&mut self, rule: DynamicRule) -> Option<DynamicAction> {
        let key = DynamicKey::from_rule(&rule);
        self.cells.insert(key, rule.action)
    }

    /// Elimina la celda `(from, to, kind)` y devuelve la acción que contenía.
    pub fn remove(&mut self, rule: &DynamicRule) -> Option<DynamicAction> {
        let key = DynamicKey::from_rule(rule);
        self.cells.remove(&key)
    }

    /// Devuelve la acción almacenada en la celda `(from, to, kind)`.
    pub fn get(&self, rule: &DynamicRule) -> Option<DynamicAction> {
        let key = DynamicKey::from_rule(rule);
        self.cells.get(&key).copied()
    }

    /// Todas las reglas de la matriz (orden determinista por su texto).
    pub fn rules(&self) -> Vec<DynamicRule> {
        let mut out: Vec<DynamicRule> = self
            .cells
            .iter()
            .map(|(k, action)| DynamicRule {
                from: k.from.clone(),
                to: k.to.clone(),
                kind: k.kind,
                action: *action,
            })
            .collect();
        out.sort_by_key(|r| r.to_string());
        out
    }

    /// `true` si la matriz no tiene celdas.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Número de celdas de la matriz.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Vacía la matriz.
    pub fn clear(&mut self) {
        self.cells.clear();
    }

    /// Evalúa la matriz para `(source_host, dest_host, kind)`.
    ///
    /// Gana la regla aplicable con mayor especificidad: número de etiquetas de
    /// `from`, número de etiquetas de `to`, tipo específico (1) frente a `All`
    /// (0), y acción efectiva (Allow/Block = 1) frente a Noop (0). En caso de
    /// empate: `Allow` > `Block` > `Noop`. Sin reglas aplicables devuelve
    /// `None`. Un host vacío solo casa con `from`/`to` = `None` (`*`).
    pub fn action_for(
        &self,
        source_host: &str,
        dest_host: &str,
        kind: DynamicType,
    ) -> Option<DynamicAction> {
        self.winning_rule(source_host, dest_host, kind)
            .map(|r| r.action)
    }

    /// Devuelve la regla (celda) ganadora para `(source_host, dest_host, kind)`
    /// según la misma precedencia que [`DynamicMatrix::action_for`].
    pub(crate) fn winning_rule(
        &self,
        source_host: &str,
        dest_host: &str,
        kind: DynamicType,
    ) -> Option<DynamicRule> {
        let src = normalize_query_host(source_host);
        let dst = normalize_query_host(dest_host);
        let mut best: Option<((usize, usize, u8, u8), DynamicRule)> = None;
        for (key, action) in &self.cells {
            if !(key.kind == kind || key.kind == DynamicType::All) {
                continue;
            }
            let from_labels = match &key.from {
                None => 0usize,
                Some(domain) => {
                    if src.is_empty() || !host_matches(&src, domain) {
                        continue;
                    }
                    label_count(domain)
                }
            };
            let to_labels = match &key.to {
                None => 0usize,
                Some(domain) => {
                    if dst.is_empty() || !host_matches(&dst, domain) {
                        continue;
                    }
                    label_count(domain)
                }
            };
            let specific_type = if key.kind == DynamicType::All {
                0u8
            } else {
                1u8
            };
            let effective = if action.is_effective() { 1u8 } else { 0u8 };
            let score = (from_labels, to_labels, specific_type, effective);
            let better = match &best {
                None => true,
                Some((best_score, best_rule)) => {
                    score > *best_score
                        || (score == *best_score && action.rank() > best_rule.action.rank())
                }
            };
            if better {
                best = Some((
                    score,
                    DynamicRule {
                        from: key.from.clone(),
                        to: key.to.clone(),
                        kind: key.kind,
                        action: *action,
                    },
                ));
            }
        }
        best.map(|(_, rule)| rule)
    }

    /// Sinónimo de [`DynamicMatrix::action_for`].
    pub fn evaluate(
        &self,
        source_host: &str,
        dest_host: &str,
        kind: DynamicType,
    ) -> Option<DynamicAction> {
        self.action_for(source_host, dest_host, kind)
    }

    /// Parsea texto en formato "My rules" e inserta las reglas válidas.
    ///
    /// Se ignoran líneas vacías y comentarios (`!` o `#`). Devuelve un resultado
    /// por cada línea con contenido (no vacía ni comentario).
    pub fn parse_rules(&mut self, text: &str) -> Vec<Result<DynamicRule, String>> {
        let mut results = Vec::new();
        for raw in text.lines() {
            let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('#') {
                continue;
            }
            match parse_dynamic_line(line) {
                Ok(rule) => {
                    self.set(rule.clone());
                    results.push(Ok(rule));
                }
                Err(err) => results.push(Err(err)),
            }
        }
        results
    }
}
