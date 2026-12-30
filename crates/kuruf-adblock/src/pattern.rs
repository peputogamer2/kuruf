// SPDX-License-Identifier: GPL-3.0-or-later
//! Patrones de filtros de red: comodines/separadores (`||`, `|`, `*`, `^`) y
//! regex `/.../`, además de la extracción de 4-gramas para el índice.

use regex::Regex;

/// Patrón compilado de un filtro de red.
#[derive(Clone, Debug)]
pub(crate) enum Pattern {
    /// Patrón con comodines, anclas y separadores.
    Wildcard(WildcardPattern),
    /// Regex `/.../` compilada (ya con `case_insensitive` según `$match-case`).
    Regex(Regex),
}

impl Pattern {
    /// Evalúa el patrón contra la URL completa.
    pub fn is_match(&self, url: &str, match_case: bool) -> bool {
        match self {
            Pattern::Wildcard(w) => w.is_match(url, match_case),
            Pattern::Regex(re) => re.is_match(url),
        }
    }
}

/// Un átomo de un segmento literal: byte literal o separador `^`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Atom {
    Lit(u8),
    Sep,
}

/// Patrón con comodines ya troceado en segmentos separados por `*`.
#[derive(Clone, Debug)]
pub(crate) struct WildcardPattern {
    pub host_anchor: bool,
    pub left_anchor: bool,
    pub right_anchor: bool,
    pub leading_star: bool,
    /// Segmentos no vacíos; cada uno es una secuencia fija de átomos.
    pub segments: Vec<Vec<Atom>>,
    /// `true` si el patrón (tras quitar anclas) es vacío: nunca coincide.
    pub never: bool,
}

/// `true` si el byte es un separador de URL según la sintaxis Adblock (`^`):
/// cualquier cosa que no sea letra, dígito, `_`, `-`, `.` o `%`.
#[inline]
fn is_separator_byte(b: u8) -> bool {
    !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' || b == b'%')
}

#[inline]
fn byte_eq(url_byte: u8, pat_byte: u8, match_case: bool) -> bool {
    if match_case {
        url_byte == pat_byte
    } else {
        url_byte.eq_ignore_ascii_case(&pat_byte)
    }
}

/// Intenta casar `seg` comenzando exactamente en `pos`.
/// Devuelve la posición siguiente al último byte consumido. Un `^` final en el
/// fin de la URL casa consumiendo cero bytes.
fn segment_match_at(seg: &[Atom], url: &[u8], pos: usize, match_case: bool) -> Option<usize> {
    let mut consumed = 0usize;
    for (i, atom) in seg.iter().enumerate() {
        let idx = pos + i;
        match atom {
            Atom::Lit(b) => {
                if idx >= url.len() || !byte_eq(url[idx], *b, match_case) {
                    return None;
                }
                consumed = i + 1;
            }
            Atom::Sep => {
                if idx >= url.len() {
                    if i == seg.len() - 1 && idx == url.len() {
                        // Separador al final de la URL: casa sin consumir.
                        return Some(idx);
                    }
                    return None;
                }
                if !is_separator_byte(url[idx]) {
                    return None;
                }
                consumed = i + 1;
            }
        }
    }
    Some(pos + consumed)
}

/// Busca la primera posición `q >= from` en la que `seg` casa.
fn find_segment(seg: &[Atom], url: &[u8], from: usize, match_case: bool) -> Option<usize> {
    let n = url.len();
    let mut q = from;
    while q <= n {
        // Comprobación rápida del primer átomo antes de recorrer el segmento.
        let quick_ok = match seg.first() {
            Some(Atom::Lit(b)) => q < n && byte_eq(url[q], *b, match_case),
            Some(Atom::Sep) => q < n && is_separator_byte(url[q]),
            None => false,
        };
        if quick_ok {
            if let Some(next) = segment_match_at(seg, url, q, match_case) {
                return Some(next);
            }
        }
        q += 1;
    }
    None
}

/// Cuerpo con segmentos fijos separados por `*`. `first_anchored` indica que el
/// primer segmento debe empezar exactamente en `start` (si no, se busca desde
/// `start`, que es lo que hace un `*` inicial o un patrón sin ancla izquierda).
fn match_body(
    url: &[u8],
    start: usize,
    first_anchored: bool,
    segs: &[Vec<Atom>],
    right_anchor: bool,
    match_case: bool,
) -> bool {
    let n = url.len();
    if start > n {
        return false;
    }
    if segs.is_empty() {
        // Patrón "*" (solo comodines): coincide con cualquier URL.
        return true;
    }
    let mut pos = start;
    for (i, seg) in segs.iter().enumerate() {
        let is_first = i == 0;
        let is_last = i + 1 == segs.len();
        if is_last && right_anchor {
            let l = seg.len();
            let ends_with_sep = matches!(seg.last(), Some(Atom::Sep));
            let mut candidates: [Option<usize>; 2] = [None, None];
            if ends_with_sep && n + 1 >= l {
                // El separador final casa en el fin de la URL consumiendo 0.
                candidates[0] = Some(n + 1 - l);
            }
            if n >= l {
                // El último átomo consume un byte de la URL.
                candidates[1] = Some(n - l);
            }
            for q in candidates.into_iter().flatten() {
                if is_first && first_anchored && q != pos {
                    continue;
                }
                if q < pos {
                    continue;
                }
                if let Some(next) = segment_match_at(seg, url, q, match_case) {
                    if next == n {
                        return true;
                    }
                }
            }
            return false;
        }
        if is_first && first_anchored {
            match segment_match_at(seg, url, pos, match_case) {
                Some(next) => pos = next,
                None => return false,
            }
        } else {
            match find_segment(seg, url, pos, match_case) {
                Some(next) => pos = next,
                None => return false,
            }
        }
    }
    true
}

/// Posiciones del inicio del host y de cada etiqueta tras un punto dentro del
/// host (incluye siempre la posición 0).
fn host_boundaries(url: &[u8]) -> Vec<usize> {
    let n = url.len();
    let mut out = vec![0usize];
    // Buscar "://".
    let mut host_start = 0usize;
    let mut i = 0usize;
    while i + 2 < n {
        if url[i] == b':' && url[i + 1] == b'/' && url[i + 2] == b'/' {
            host_start = i + 3;
            break;
        }
        i += 1;
    }
    if host_start >= n {
        return out;
    }
    if host_start > 0 {
        out.push(host_start);
    }
    let mut host_end = n;
    let mut j = host_start;
    while j < n {
        let b = url[j];
        if b == b'/' || b == b'?' || b == b'#' {
            host_end = j;
            break;
        }
        j += 1;
    }
    // Si hay userinfo (`user:pass@host`), el host empieza tras la última '@'.
    let mut last_at: Option<usize> = None;
    let mut k = host_start;
    while k < host_end {
        if url[k] == b'@' {
            last_at = Some(k);
        } else if url[k] == b'.' && k + 1 < host_end {
            out.push(k + 1);
        }
        k += 1;
    }
    if let Some(at) = last_at {
        if at + 1 < host_end {
            out.push(at + 1);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl WildcardPattern {
    /// Parsea un patrón Adblock (sin `@@` ni opciones; ya troceado de regex).
    pub fn parse(raw: &str) -> Self {
        let bytes = raw.as_bytes();
        let mut host_anchor = false;
        let mut left_anchor = false;
        let mut right_anchor = false;
        let mut s: &[u8] = bytes;
        if s.starts_with(b"||") {
            host_anchor = true;
            s = &s[2..];
        } else if s.starts_with(b"|") {
            left_anchor = true;
            s = &s[1..];
        }
        if s.ends_with(b"|") {
            right_anchor = true;
            s = &s[..s.len() - 1];
        }
        let leading_star = s.starts_with(b"*");
        if s.is_empty() {
            return WildcardPattern {
                host_anchor,
                left_anchor,
                right_anchor,
                leading_star,
                segments: Vec::new(),
                never: true,
            };
        }
        let mut segments: Vec<Vec<Atom>> = Vec::new();
        for piece in s.split(|b| *b == b'*') {
            if piece.is_empty() {
                continue;
            }
            let mut seg = Vec::with_capacity(piece.len());
            for b in piece {
                if *b == b'^' {
                    seg.push(Atom::Sep);
                } else {
                    seg.push(Atom::Lit(*b));
                }
            }
            segments.push(seg);
        }
        WildcardPattern {
            host_anchor,
            left_anchor,
            right_anchor,
            leading_star,
            segments,
            never: false,
        }
    }

    /// Evalúa el patrón contra la URL completa.
    pub fn is_match(&self, url: &str, match_case: bool) -> bool {
        if self.never {
            return false;
        }
        let bytes = url.as_bytes();
        if self.left_anchor {
            return match_body(
                bytes,
                0,
                !self.leading_star,
                &self.segments,
                self.right_anchor,
                match_case,
            );
        }
        if self.host_anchor {
            if self.leading_star {
                return match_body(
                    bytes,
                    0,
                    false,
                    &self.segments,
                    self.right_anchor,
                    match_case,
                );
            }
            for boundary in host_boundaries(bytes) {
                if match_body(
                    bytes,
                    boundary,
                    true,
                    &self.segments,
                    self.right_anchor,
                    match_case,
                ) {
                    return true;
                }
            }
            return false;
        }
        match_body(
            bytes,
            0,
            false,
            &self.segments,
            self.right_anchor,
            match_case,
        )
    }
}

/// Convierte 4 bytes (ya en minúsculas ASCII) en una clave `u32`.
#[inline]
pub(crate) fn gram_key(bytes: [u8; 4]) -> u32 {
    u32::from_le_bytes(bytes)
}

/// Extrae los 4-gramas de las secuencias alfanuméricas de longitud ≥ 4 del
/// cuerpo de un patrón (sin anclas ni opciones). Se deduplican y se limita su
/// número para acotar el coste de indexación.
pub(crate) fn extract_grams(body: &str) -> Vec<u32> {
    const MAX_GRAMS: usize = 32;
    let mut out: Vec<u32> = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if !bytes[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let run = &bytes[start..i];
        if run.len() >= 4 {
            for w in run.windows(4) {
                let key = gram_key([
                    w[0].to_ascii_lowercase(),
                    w[1].to_ascii_lowercase(),
                    w[2].to_ascii_lowercase(),
                    w[3].to_ascii_lowercase(),
                ]);
                if !out.contains(&key) {
                    out.push(key);
                    if out.len() >= MAX_GRAMS {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Devuelve los 4-gramas (ordenados y sin duplicados) de la URL en minúsculas.
pub(crate) fn url_grams(url: &str) -> Vec<u32> {
    let lower = url.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if bytes.len() < 4 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(bytes.len() - 3);
    for w in bytes.windows(4) {
        out.push(gram_key([w[0], w[1], w[2], w[3]]));
    }
    out.sort_unstable();
    out.dedup();
    out
}
