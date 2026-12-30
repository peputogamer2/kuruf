# Swarm de Kürüf

Swarm pequeño y por olas. Cada agente es dueño de un conjunto disjunto de archivos y
entrega código compilado, testeado y documentado. El integrador (sesión principal)
revisa, integra, arregla y hace los commits.

## Reglas de convivencia

1. Leer `docs/CONTRACTS.md` (contrato de la ola) y el brief propio en `swarm/briefs/`.
2. **Solo editar los archivos del propio crate** (o `chromium/` + `scripts/` para el
   agente D) y `swarm/reports/<agente>.md`. No tocar `Cargo.toml` raíz, `.gitignore`,
   `README.md`, `docs/` ni crates ajenos. No ejecutar `git commit`, `git push`,
   `git checkout` ni `git clean`.
3. Añadir dependencias solo en el `Cargo.toml` propio, con versión explícita, y
   comprobar que resuelven/compilan en este entorno.
4. Entorno Windows + PowerShell 5.1:
   - `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` antes de usar `rustc`/`cargo`.
   - No usar `&&`; usar `;` o `if ($LASTEXITCODE -eq 0) { ... }`.
   - `gcc` (WinLibs, vía scoop) puede no estar aún en el PATH de un shell ya abierto:
     añadir `C:\Users\Isban\scoop\shims` al PATH si hace falta compilar crates con C.
5. Calidad: sin pánicos con entrada externa, tests offline que pasen, rustdoc en lo
   público, cabecera SPDX GPL-3.0-or-later en cada archivo fuente.
6. Al terminar: escribir `swarm/reports/<agente>.md` (qué se hizo, decisiones, tests,
   limitaciones conocidas) y responder con un resumen breve.

## Olas

| Ola | Agentes | Ámbito |
|---|---|---|
| 1 | A (adblock + resources), B (privacy + config), C (lists), D (fork Chromium) | Núcleo del escudo y capa de fork, en paralelo |
| 2 | E (proxy MITM), F (UI egui) | Se lanzan cuando `kuruf-engine` compila |
| — | Integrador | `kuruf-engine`, `kuruf-ffi`, `kuruf-cli`, docs, CI, revisión, commits |

## Archivos de trabajo

- `swarm/briefs/<agente>.md` — encargo detallado.
- `swarm/reports/<agente>.md` — informe de cierre del agente.
- `docs/CONTRACTS.md` — contrato de APIs y semántica.
