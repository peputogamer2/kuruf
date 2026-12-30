# Vendor: ungoogled-chromium-windows `159.0.8154.112-1.1`

Capa de parches y utilidades **específicas de Windows** de ungoogled-chromium,
vendorizada para la compilación cruzada Linux→Windows de Kürüf
(`scripts/build-chromium-cross-win.sh`). Se aplica **después** de la pila principal
de ungoogled-chromium (`../ungoogled-chromium/patches`, tag `159.0.8154.112-1`),
igual que hace el `build.py` oficial de ungoogled-chromium-windows.

- **Origen**: https://github.com/ungoogled-software/ungoogled-chromium-windows
- **Tag**: `159.0.8154.112-1.1` (Chromium 159.0.8154.112)
- **Tarball**: `https://github.com/ungoogled-software/ungoogled-chromium-windows/archive/refs/tags/159.0.8154.112-1.1.tar.gz`
- **SHA-256 del tarball**: `92283f89854b6d38f682632a1ea9cd40c6f6cf14d6e197e12a664128674ee741`
- **Licencia**: BSD-3-Clause (`LICENSE`, Copyright (c) ungoogled-chromium Authors)

## Contenido vendorizado

| Ruta | Descripción |
|---|---|
| `patches/series` + `patches/ungoogled-chromium/windows/*.patch` | **25 parches** de Windows (58 598 B): desactivan RLZ, registro de eventos, machine-id, cifrado, `rc.py`, reordenado de imports, etc.; arreglan compilación con Rust, GN, clang-format, bison, TypeScript, avisos, etc. |
| `LICENSE` | Licencia BSD-3-Clause del proyecto |
| `flags.windows.gn` | args GN de referencia del proyecto (no se usa directamente; Kürüf usa `chromium/args.gn`) |
| `downloads.ini` | Herramientas de host para build **nativo** en Windows (LLVM 23.1.0, ninja, Rust, node, go, bison…). Referencia; **no se usa en la vía cruzada** (el host es Linux) |
| `README.md` | Documentación original del proyecto |
| `SHA256SUMS` | SHA-256 de los 30 archivos vendorizados |

No se copiaron `pruning.list` ni `domain_substitution.list` de este repo porque son
idénticos en tamaño y contenido a los de `../ungoogled-chromium/` (ya vendorizados).
Tampoco se copiaron `build.py`, `package.py`, `devutils/` ni el submódulo
`ungoogled-chromium` (la pila principal ya está en `../ungoogled-chromium/`).

## Verificación

```bash
python3 - <<'PY'
import hashlib, pathlib
root = pathlib.Path("chromium/upstream/ungoogled-chromium-windows")
ok = 0
for line in (root / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
    digest, rel = line.split("  ", 1)
    got = hashlib.sha256((root / rel).read_bytes()).hexdigest()
    assert got == digest, rel
    ok += 1
print(f"OK: {ok} archivos verificados")
PY
```

## Nota sobre la compilación cruzada

Los parches de `patches/` están pensados para el flujo **nativo** de
ungoogled-chromium-windows (`build.py` + `downloads.ini` descarga herramientas de host
para Windows). En la vía cruzada desde Linux el host es Linux, así que:

- Por defecto, `scripts/build-chromium-cross-win.sh` aplica **solo la pila principal**
  de ungoogled-chromium (parches agnósticos de plataforma) + los args de Kürüf.
- Con `--with-win-patches` aplica también estos 25 parches de Windows (orden oficial:
  primero `../ungoogled-chromium/patches`, después estos). Es **experimental**: algunos
  parches esperan las herramientas de host que descarga `downloads.ini`
  (`third_party/rust-toolchain-x64`, LLVM de Windows, etc.), que en un host Linux no
  aplican tal cual. Ver `docs/CROSS_WIN.md`.
