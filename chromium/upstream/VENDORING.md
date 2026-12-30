# Procedencia del vendor `ungoogled-chromium` (Kürüf)

Este directorio contiene una copia **verbatim** del repositorio de configuración de
[ungoogled-chromium](https://github.com/ungoogled-software/ungoogled-chromium) fijado
para Kürüf. No es el árbol de fuentes de Chromium: son los parches, utilidades Python,
listas de poda/sustitución de dominios y flags GN de ungoogled-chromium.

| Campo | Valor |
|---|---|
| Repositorio | `https://github.com/ungoogled-software/ungoogled-chromium` |
| Tag anotado | `159.0.8154.112-1` |
| Objeto tag (SHA-1) | `fd9b1e4db7b85cf181bd5d36986cdea6d53a409c` |
| Commit del tag (SHA-1) | `f14b2da7fafc8546ae2b303fcbb5df360ecb04a3` |
| Fecha del tag | `2026-12-17T23:35:22Z` |
| Mensaje del tag | `Update to Chromium 159.0.8154.112` |
| Versión de Chromium | `159.0.8154.112` (`chromium_version.txt`, revisión `1` en `revision.txt`) |
| URL del tarball | `https://codeload.github.com/ungoogled-software/ungoogled-chromium/tar.gz/refs/tags/159.0.8154.112-1` |
| SHA-256 del tarball descargado | `4dceeef97226a866d3c797f723a35c9b681fa1d40812c17f7d826950d7121ff4` |
| Tamaño del tarball | 663 091 bytes |
| Fecha de descarga | 2026-12-30 |
| Licencia | BSD-3-Clause (texto completo en `ungoogled-chromium/LICENSE`) |

El tarball de `codeload.github.com` se genera bajo demanda, por lo que su SHA-256
puede variar si GitHub cambia parámetros de compresión; la referencia estable de
integridad es el commit del tag y, sobre todo, el archivo
`ungoogled-chromium/SHA256SUMS`, que fija el SHA-256 de **cada uno** de los 195
archivos vendorizados.

## Contenido vendorizado

- `ungoogled-chromium/patches/` — 107 `.patch` listados en `series`
  (1 059 784 bytes en los `.patch` + 6 426 bytes de `series` = 1 066 210 bytes
  en `patches/`; todos los `.patch` del directorio están en `series`, sin huérfanos).
- `ungoogled-chromium/utils/` — utilidades Python 3 de ungoogled (`patches.py`,
  `domain_substitution.py`, `prune_binaries.py`, `downloads.py`, `clone.py`,
  `filescfg.py`, `make_domsub_script.py`, `_common.py`, `_extraction.py`, tests y
  `third_party/`), copiadas tal cual, sin modificar.
- `ungoogled-chromium/flags.gn`, `pruning.list`, `domain_substitution.list`,
  `domain_regex.list`, `downloads.ini`.
- `ungoogled-chromium/docs/`, `devutils/`, `.github/`, metadatos y `LICENSE`.
- `ungoogled-chromium/SHA256SUMS` — añadido por Kürüf (no existe en upstream):
  `sha256sum` de todos los archivos, con rutas relativas POSIX, en orden alfabético.

Totales: **195 archivos**, **3 502 407 bytes** (3 420,3 KiB) sin contar `SHA256SUMS`.

## Verificación offline

```powershell
python scripts/check-chromium-vendor.py
# o:
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-fork.ps1
```

El verificador comprueba: SHA-256 de cada archivo, ausencia de archivos sin listar,
existencia de cada patch de `patches/series`, ausencia de `.patch` huérfanos,
`chromium_version.txt == 159.0.8154.112`, `revision.txt == 1` y que `flags.gn` no
tiene claves duplicadas.

## Qué no está aquí

- El código fuente de Chromium 159.0.8154.112 (se obtiene con `depot_tools` o con
  `utils/downloads.py`; ver `scripts/build-chromium.*` y `docs/CHROMIUM_FORK.md`).
- Los parches específicos de plataforma de los repositorios de empaquetado
  (`ungoogled-chromium-windows`, `ungoogled-chromium-portablelinux`, etc.). El
  repositorio principal lo advierte en `docs/building.md`: su flujo genérico no es
  suficiente por sí solo para empaquetar en todas las plataformas. Kürüf no los
  vendoriza en esta ola; se documenta como trabajo pendiente.
- Los cambios de marca de Kürüf (overlay, `args.gn`) viven en `chromium/args.gn` y
  `chromium/overlay/`, no dentro de este árbol upstream.

## Créditos y licencia

ungoogled-chromium es Copyright (c) 2015-2026 The ungoogled-chromium Authors y se
distribuye bajo BSD-3-Clause. Su texto de licencia está en
`ungoogled-chromium/LICENSE`; la atribución para Kürüf está en
`chromium/overlay/THIRD_PARTY_NOTICES.md`. Chromium es Copyright The Chromium
Authors, BSD-3-Clause. Kürüf (el fork y su capa propia) se distribuye bajo
GPL-3.0-or-later. El `NOTICE` raíz del repositorio (propiedad del integrador) debe
incluir la mención a ungoogled-chromium; se propone el texto en
`chromium/overlay/THIRD_PARTY_NOTICES.md`.
