// SPDX-License-Identifier: GPL-3.0-or-later
//! Historial de navegación local y persistente de Kürüf.
//!
//! Se guarda en `<data_dir>/history.json` (como máximo [`MAX_HISTORY_ENTRIES`]
//! entradas, la más reciente primero). Toda la escritura es tolerante a errores: si
//! el disco falla, la interfaz sigue funcionando con el historial en memoria. Este
//! módulo **nunca** accede a la red.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Número máximo de entradas conservadas en el historial.
pub const MAX_HISTORY_ENTRIES: usize = 500;

/// Entrada del historial de navegación.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// URL visitada.
    pub url: String,
    /// Título mostrado en la pestaña.
    pub title: String,
    /// Marca de tiempo UNIX (segundos) de la visita más reciente.
    pub visited_at_unix: u64,
}

/// Segundos UNIX actuales (0 si el reloj del sistema es anterior a 1970).
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Historial en memoria con persistencia local tolerante a fallos.
#[derive(Clone, Debug)]
pub struct HistoryStore {
    path: PathBuf,
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    /// Carga el historial de `path`. Si el archivo no existe o está corrupto devuelve
    /// un historial vacío (nunca falla).
    pub fn load(path: PathBuf) -> Self {
        let entries = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<HistoryEntry>>(&text).ok())
            .map(|mut list| {
                list.retain(|e| !e.url.trim().is_empty());
                list.truncate(MAX_HISTORY_ENTRIES);
                list
            })
            .unwrap_or_default();
        Self { path, entries }
    }

    /// Ruta del archivo `history.json`.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Entradas del historial, de la más reciente a la más antigua.
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Registra una visita: mueve la URL al principio (sin duplicados), recorta a
    /// [`MAX_HISTORY_ENTRIES`] e intenta guardar en disco.
    pub fn record(&mut self, url: &str, title: &str, timestamp_unix: u64) {
        let url = url.trim();
        if url.is_empty() {
            return;
        }
        self.entries.retain(|e| e.url != url);
        let title = if title.trim().is_empty() {
            url
        } else {
            title.trim()
        };
        self.entries.insert(
            0,
            HistoryEntry {
                url: url.to_string(),
                title: title.to_string(),
                visited_at_unix: timestamp_unix,
            },
        );
        self.entries.truncate(MAX_HISTORY_ENTRIES);
        self.save();
    }

    /// Vacía el historial en memoria e intenta borrar el archivo.
    pub fn clear(&mut self) {
        self.entries.clear();
        let _ = fs::remove_file(&self.path);
    }

    /// Guarda el historial en disco (escritura atómica dentro de lo posible).
    ///
    /// Los errores se ignoran: el historial es un dato auxiliar y la UI no debe
    /// romperse por un disco lleno o de solo lectura.
    pub fn save(&self) {
        let _ = self.save_inner();
    }

    fn save_inner(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }
        let json = serde_json::to_string_pretty(&self.entries).map_err(std::io::Error::other)?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes())?;
        match fs::rename(&tmp, &self.path) {
            Ok(()) => Ok(()),
            Err(first) => {
                // En Windows `rename` no sobrescribe: se borra el destino y se reintenta.
                match fs::remove_file(&self.path) {
                    Ok(()) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => {
                        let _ = fs::remove_file(&tmp);
                        return Err(first);
                    }
                }
                match fs::rename(&tmp, &self.path) {
                    Ok(()) => Ok(()),
                    Err(second) => {
                        let _ = fs::remove_file(&tmp);
                        Err(second)
                    }
                }
            }
        }
    }
}

/// Formatea una antigüedad como «hace X» en español.
pub fn format_relative(now: u64, then: u64) -> String {
    let delta = now.saturating_sub(then);
    if delta < 45 {
        "ahora mismo".to_string()
    } else if delta < 3600 {
        format!("hace {} min", delta / 60)
    } else if delta < 86_400 {
        let hours = delta / 3600;
        if hours == 1 {
            "hace 1 hora".to_string()
        } else {
            format!("hace {hours} horas")
        }
    } else if delta < 86_400 * 30 {
        let days = delta / 86_400;
        if days == 1 {
            "hace 1 día".to_string()
        } else {
            format!("hace {days} días")
        }
    } else if delta < 86_400 * 365 {
        let months = delta / (86_400 * 30);
        if months == 1 {
            "hace 1 mes".to_string()
        } else {
            format!("hace {months} meses")
        }
    } else {
        let years = delta / (86_400 * 365);
        if years == 1 {
            "hace 1 año".to_string()
        } else {
            format!("hace {years} años")
        }
    }
}

/// Antigüedad compacta para metadatos (caché de listas): «ahora», «hace 5 min»,
/// «hace 3 h», «hace 2 días», «hace 8 meses».
pub fn format_age_compact(now: u64, then: u64) -> String {
    let delta = now.saturating_sub(then);
    if delta < 60 {
        "ahora mismo".to_string()
    } else if delta < 3600 {
        format!("hace {} min", delta / 60)
    } else if delta < 86_400 {
        format!("hace {} h", delta / 3600)
    } else if delta < 86_400 * 30 {
        let days = delta / 86_400;
        if days == 1 {
            "hace 1 día".to_string()
        } else {
            format!("hace {days} días")
        }
    } else if delta < 86_400 * 365 {
        let months = delta / (86_400 * 30);
        if months == 1 {
            "hace 1 mes".to_string()
        } else {
            format!("hace {months} meses")
        }
    } else {
        let years = delta / (86_400 * 365);
        if years == 1 {
            "hace 1 año".to_string()
        } else {
            format!("hace {years} años")
        }
    }
}

/// Convierte una marca UNIX (segundos) en `DD/MM/AAAA` (hora local no disponible,
/// se usa UTC; suficiente para mostrar la fecha de una visita antigua).
pub fn format_date(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{day:02}/{month:02}/{year:04}")
}

/// Algoritmo civil-from-days de Howard Hinnant: días desde 1970-01-01 → (año, mes, día).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_history(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kuruf-ui-hist-{}-{}-{tag}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir temporal");
        dir.join("history.json")
    }

    #[test]
    fn record_dedupes_moves_to_front_and_caps() {
        let path = temp_history("cap");
        let mut h = HistoryStore::load(path.clone());
        h.record("https://a.test/", "A", 10);
        h.record("https://b.test/", "B", 20);
        h.record("https://a.test/", "A2", 30);
        assert_eq!(h.entries().len(), 2);
        assert_eq!(h.entries()[0].url, "https://a.test/");
        assert_eq!(h.entries()[0].title, "A2");
        assert_eq!(h.entries()[1].url, "https://b.test/");
        for i in 0..(MAX_HISTORY_ENTRIES + 20) {
            h.record(&format!("https://s{i}.test/"), "S", 100 + i as u64);
        }
        assert_eq!(h.entries().len(), MAX_HISTORY_ENTRIES);
        assert_eq!(
            h.entries()[0].url,
            format!("https://s{}.test/", MAX_HISTORY_ENTRIES + 19)
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn persists_and_reloads_and_clears() {
        let path = temp_history("persist");
        let mut h = HistoryStore::load(path.clone());
        h.record("https://a.test/", "A", 100);
        h.record("https://b.test/", "B", 200);
        let h2 = HistoryStore::load(path.clone());
        assert_eq!(h2.entries(), h.entries());
        let mut h3 = h2.clone();
        h3.clear();
        assert!(h3.entries().is_empty());
        assert!(!path.exists());
        assert!(HistoryStore::load(path.clone()).entries().is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_file_loads_empty_without_panic() {
        let path = temp_history("corrupt");
        fs::write(&path, b"{esto no es json").unwrap();
        let h = HistoryStore::load(path.clone());
        assert!(h.entries().is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn relative_time_and_dates() {
        assert_eq!(format_relative(1000, 990), "ahora mismo");
        assert_eq!(format_relative(1000, 700), "hace 5 min");
        assert_eq!(format_relative(10_000, 10_000 - 3600), "hace 1 hora");
        assert_eq!(format_relative(10_000, 10_000 - 7200), "hace 2 horas");
        assert_eq!(format_relative(200_000, 200_000 - 86_400), "hace 1 día");
        assert_eq!(
            format_relative(3_000_000, 3_000_000 - 86_400 * 5),
            "hace 5 días"
        );
        assert_eq!(
            format_relative(40_000_000, 40_000_000 - 86_400 * 60),
            "hace 2 meses"
        );
        assert_eq!(
            format_relative(80_000_000, 80_000_000 - 86_400 * 400),
            "hace 1 año"
        );
        assert_eq!(format_age_compact(10_000, 10_000 - 7200), "hace 2 h");
        assert_eq!(format_age_compact(10_000, 10_000 - 30), "ahora mismo");
        // 1970-01-01 → 01/01/1970; 2026-12-30 → 30/12/2026 (20 817 días).
        assert_eq!(format_date(0), "01/01/1970");
        assert_eq!(format_date(20_817 * 86_400), "30/12/2026");
        // 2024-02-29 (año bisiesto) → 29/02/2024 (19 782 días).
        assert_eq!(format_date(19_782 * 86_400), "29/02/2024");
    }
}
