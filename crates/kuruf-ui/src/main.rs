// SPDX-License-Identifier: GPL-3.0-or-later
//! Binario `kuruf-ui`: arranca la interfaz de Kürüf con `eframe`/`egui`.
//!
//! Uso: `kuruf-ui [--config RUTA]`.
//!
//! La ventana se abre a 1280×800 (mínimo 900×600) con el título «Kürüf». El icono se
//! genera proceduralmente (escudo celeste sobre fondo oscuro): no se carga ningún
//! recurso externo. El arranque no abre ninguna conexión de red.

use std::path::PathBuf;
use std::process::ExitCode;

use eframe::egui;
use kuruf_ui::{KurufApp, APP_NAME};

const HELP: &str = "Uso: kuruf-ui [--config RUTA]

Interfaz de Kürüf (modo standalone: vista previa con el escudo real, sin red).

Opciones:
  --config RUTA   Archivo de configuración TOML (por defecto, el del usuario).
  -h, --help      Muestra esta ayuda.
";

/// Envoltorio de [`KurufApp`] como aplicación de `eframe`.
struct NativeApp {
    app: KurufApp,
}

impl eframe::App for NativeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.render(ui);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals)
    }
}

/// Icono 64×64 generado proceduralmente: escudo celeste con marca sobre fondo oscuro.
fn build_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let shield: [(f32, f32); 8] = [
        (0.0, -0.96),
        (0.76, -0.72),
        (0.84, -0.04),
        (0.66, 0.46),
        (0.0, 0.96),
        (-0.66, 0.46),
        (-0.84, -0.04),
        (-0.76, -0.72),
    ];
    let check = [(-0.34_f32, 0.02_f32), (-0.06, 0.30), (0.40, -0.24)];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Coordenadas normalizadas en [-1, 1] con y hacia abajo.
            let nx = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            // Fondo con degradado vertical suave.
            let t = (ny + 1.0) * 0.5;
            let mut rgb: [f32; 3] = [
                14.0 + (10.0 - 14.0) * t,
                22.0 + (17.0 - 22.0) * t,
                32.0 + (26.0 - 32.0) * t,
            ];
            // Esquinas redondeadas: fuera del radio → transparente.
            let cx = nx.abs() - 0.78;
            let cy = ny.abs() - 0.78;
            let outside_corner = cx > 0.0 && cy > 0.0 && (cx * cx + cy * cy) > 0.22 * 0.22;
            let inside_square = nx.abs() <= 0.98 && ny.abs() <= 0.98;
            let alpha: f32 = if inside_square && !outside_corner {
                255.0
            } else {
                0.0
            };
            if alpha > 0.0 {
                // Escudo.
                let in_shield = point_in_polygon(nx, ny, &shield);
                if in_shield {
                    rgb = [92.0, 200.0, 255.0];
                    // Marca de verificación oscura.
                    let d = dist_to_polyline(nx, ny, &check);
                    if d < 0.095 {
                        rgb = [10.0, 16.0, 23.0];
                    }
                }
            }
            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = rgb[0].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = alpha.round().clamp(0.0, 255.0) as u8;
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn point_in_polygon(x: f32, y: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn dist_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ax, ay) = a;
    let (bx, by) = b;
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f32::EPSILON {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    };
    let cx = ax + t * dx;
    let cy = ay + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn dist_to_polyline(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    pts.windows(2)
        .map(|w| dist_to_segment(px, py, w[0], w[1]))
        .fold(f32::INFINITY, f32::min)
}

fn main() -> ExitCode {
    let mut config_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => match args.next() {
                Some(value) if !value.trim().is_empty() => config_path = Some(PathBuf::from(value)),
                _ => {
                    eprintln!("kuruf-ui: falta la ruta después de --config");
                    return ExitCode::from(2);
                }
            },
            "-h" | "--help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with("--config=") => {
                let value = &other["--config=".len()..];
                if value.trim().is_empty() {
                    eprintln!("kuruf-ui: falta la ruta después de --config=");
                    return ExitCode::from(2);
                }
                config_path = Some(PathBuf::from(value));
            }
            other => {
                eprintln!("kuruf-ui: argumento no reconocido: {other}\n\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }

    let app = match KurufApp::new(config_path) {
        Ok(app) => app,
        Err(err) => {
            eprintln!("kuruf-ui: {err}");
            return ExitCode::from(1);
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("kuruf")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(build_icon()),
        ..Default::default()
    };
    match eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |_cc| Ok(Box::new(NativeApp { app }))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("kuruf-ui: no se pudo iniciar la ventana: {err}");
            ExitCode::from(1)
        }
    }
}
