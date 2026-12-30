// SPDX-License-Identifier: GPL-3.0-or-later
//! Estado de la actualización de listas en segundo plano.
//!
//! La descarga real se ejecuta en un hilo (`std::thread`) y comunica su resultado
//! por un canal `mpsc`. La interfaz solo sondea el canal sin bloquearse; mientras
//! haya una actualización en curso se pide repintar periódicamente.
//!
//! La lógica está separada del lanzador concreto ([`ListsUpdateState::start`] acepta
//! cualquier closure), de modo que los tests pueden inyectar un trabajo falso sin
//! tocar la red.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use kuruf_lists::UpdateReport;

/// Estado observable de la actualización de listas.
#[derive(Debug, Default)]
pub struct ListsUpdateState {
    rx: Option<Receiver<UpdateReport>>,
    report: Option<UpdateReport>,
    reload_offered: bool,
}

impl ListsUpdateState {
    /// Crea un estado sin actualizaciones en curso.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` si hay un hilo de actualización en marcha.
    pub fn is_updating(&self) -> bool {
        self.rx.is_some()
    }

    /// Último informe recibido, si lo hay.
    pub fn report(&self) -> Option<&UpdateReport> {
        self.report.as_ref()
    }

    /// `true` si el último informe actualizó alguna lista y aún no se ha recargado el
    /// escudo: la UI debe ofrecer el botón «Recargar escudo».
    pub fn reload_offered(&self) -> bool {
        self.reload_offered
    }

    /// Marca como atendida la oferta de recargar el escudo.
    pub fn clear_reload_offer(&mut self) {
        self.reload_offered = false;
    }

    /// Lanza `job` en un hilo nuevo y guarda el receptor del canal.
    ///
    /// No bloquea: vuelve inmediatamente. Un fallo al crear el hilo se registra como
    /// informe con una entrada en `failed`.
    pub fn start<F>(&mut self, job: F)
    where
        F: FnOnce() -> UpdateReport + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<UpdateReport>();
        self.report = None;
        self.reload_offered = false;
        let spawned = thread::Builder::new()
            .name("kuruf-lists-update".to_string())
            .spawn(move || {
                let report = job();
                // Si el receptor ya no existe (la app se cerró), el envío falla y se ignora.
                let _ = tx.send(report);
            });
        match spawned {
            Ok(_handle) => {
                self.rx = Some(rx);
            }
            Err(err) => {
                self.rx = None;
                self.report = Some(UpdateReport {
                    updated: Vec::new(),
                    failed: vec![(
                        "actualización".to_string(),
                        format!("no se pudo iniciar el hilo de actualización: {err}"),
                    )],
                    skipped: Vec::new(),
                });
            }
        }
    }

    /// Sondea el canal sin bloquear. Devuelve el informe la primera vez que llega.
    ///
    /// Si el hilo terminó sin enviar nada (por ejemplo, porque entró en pánico), se
    /// sintetiza un informe con el error para que la UI no se quede «descargando».
    pub fn poll(&mut self) -> Option<UpdateReport> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(report) => {
                self.rx = None;
                self.reload_offered = !report.updated.is_empty();
                self.report = Some(report.clone());
                Some(report)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.reload_offered = false;
                let report = UpdateReport {
                    updated: Vec::new(),
                    failed: vec![(
                        "actualización".to_string(),
                        "el hilo de actualización terminó de forma inesperada".to_string(),
                    )],
                    skipped: Vec::new(),
                };
                self.report = Some(report.clone());
                Some(report)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    #[test]
    fn start_does_not_block_and_poll_delivers_report() {
        let (gate_tx, gate_rx) = channel::<()>();
        let mut state = ListsUpdateState::new();
        state.start(move || {
            let _ = gate_rx.recv();
            UpdateReport {
                updated: vec!["easylist".into()],
                failed: vec![("pgl".into(), "HTTP 503".into())],
                skipped: vec!["kuruf-internal".into()],
            }
        });
        // El hilo está esperando la señal: start no se ha bloqueado.
        assert!(state.is_updating());
        assert!(state.report().is_none());
        assert!(state.poll().is_none());
        gate_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got = None;
        while Instant::now() < deadline {
            if let Some(report) = state.poll() {
                got = Some(report);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let report = got.expect("informe recibido a tiempo");
        assert_eq!(report.updated, vec!["easylist".to_string()]);
        assert_eq!(report.failed.len(), 1);
        assert!(!state.is_updating());
        assert!(state.reload_offered());
        assert!(state.poll().is_none());
        state.clear_reload_offer();
        assert!(!state.reload_offered());
    }

    #[test]
    fn panicking_job_surfaces_as_failed_report() {
        let mut state = ListsUpdateState::new();
        state.start(|| panic!("fallo simulado del hilo"));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut got = None;
        while Instant::now() < deadline {
            if let Some(report) = state.poll() {
                got = Some(report);
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let report = got.expect("informe sintetizado");
        assert!(report.updated.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].1.contains("inesperada"));
        assert!(!state.is_updating());
        assert!(!state.reload_offered());
    }
}
