# El swarm de Kürüf

Kürüf se construyó con un **swarm pequeño**: 6 agentes especializados en dos olas
+ el integrador (la sesión principal). La clave para que varios agentes trabajaran a
la vez sin pisarse fue escribir primero un **contrato de APIs y semántica**
([`CONTRACTS.md`](CONTRACTS.md)) y asignar a cada agente un conjunto **disjunto** de
archivos.

## Reglas del swarm

1. Un agente = un dueño de archivos. Nadie toca crates ajenos, el `Cargo.toml` raíz ni
   hace commits; el integrador revisa, arregla, prueba en conjunto y commitea.
2. Cada agente recibe un brief detallado en `swarm/briefs/` y deja un reporte en
   `swarm/reports/`.
3. Los contratos mandan: nombres, firmas, semántica y casos límite están escritos
   antes de empezar; lo ambiguo se resuelve siendo fiel a uBlock Origin y se documenta.
4. Todo se compila y se prueba en la misma máquina (Windows, Rust 1.101,
   `x86_64-pc-windows-gnu`); los tests son offline.
5. Honestidad técnica: los reportes separan lo verificado de lo no verificable.

## Ola 1 — núcleo del escudo y fork (en paralelo)

| Agente | Crates / carpeta | Encargo | Reporte |
|---|---|---|---|
| **A** | `kuruf-resources`, `kuruf-adblock` | 17 scriptlets JS propios, recursos neutered, motor uBO-like completo: red indexada, cosmética, procedurales, scriptlets, HTML filters, matriz dinámica, `$removeparam` | [`agente-a-adblock.md`](../swarm/reports/agente-a-adblock.md) |
| **B** | `kuruf-privacy`, `kuruf-config` | Saneamiento de peticiones (GPC, Referer, parámetros, client hints, HTTPS, hardening JS) y configuración TOML validada con defaults privados | [`agente-b-privacy-config.md`](../swarm/reports/agente-b-privacy-config.md) |
| **C** | `kuruf-lists` | Catálogo verificado de 11 listas, lista interna propia, caché atómica SHA-256, descarga y actualización | [`agente-c-lists.md`](../swarm/reports/agente-c-lists.md) |
| **D** | `chromium/`, `scripts/`, `docs/CHROMIUM_FORK.md` | Vendorizar ungoogled-chromium 159.0.8154.112-1 con SHA-256, `args.gn` de des-Googlificación + ligereza, overlay de marca, orquestador de build, verificador offline y documentación del fork | [`agente-d-chromium.md`](../swarm/reports/agente-d-chromium.md) |

Mientras tanto, el integrador escribió `kuruf-engine` (API `Shield`), `kuruf-ffi`
(ABI C/JSON), `kuruf-cli`, la documentación base y el andamiaje del repo.

## Ola 2 — proxy y UI (en paralelo, con el núcleo ya compilando)

| Agente | Crate | Encargo | Reporte |
|---|---|---|---|
| **E** | `kuruf-proxy` | Proxy local HTTP/HTTPS con MITM (CA propio, certificados hoja por host), bloqueo/redirección, privacidad, inyección de CSS/JS en HTML, CSP, bin `kuruf-proxy` | [`agente-e-proxy.md`](../swarm/reports/agente-e-proxy.md) |
| **F** | `kuruf-ui` | Shell de navegador en Rust con egui/eframe: pestañas, omnibox (DuckDuckGo), página nueva, vista previa, panel del escudo, ajustes de privacidad/filtros/listas/proxy, historial, temas Kürüf | [`agente-f-ui.md`](../swarm/reports/agente-f-ui.md) |

## Integración y QA (integrador)

- Revisión de cada crate contra el contrato y arreglo de interfaces.
- Tests de integración con listas reales descargadas (`kuruf lists update`).
- Prueba de humo real del proxy con `curl` (HTTP y HTTPS MITM).
- `cargo fmt`, `cargo test --workspace`, builds release y medición de tamaños.
- CI de GitHub Actions, commits y publicación en GitHub.

## Por qué dos olas

Los agentes E y F dependen de la API real de `kuruf-engine` (que a su vez depende de
los crates de la ola 1). Lanzarlos antes obligaría a adivinar firmas y retrabajar.
Lanzarlos después permite que programen contra código que ya compila y pasa tests.
