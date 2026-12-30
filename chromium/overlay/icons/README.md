# Iconos de Kürüf

Generados por `chromium/overlay/tools/generate-icons.py` (Python 3, solo
biblioteca estándar; sin dependencias externas). El diseño es determinista:
ejecutar el script dos veces produce exactamente los mismos bytes.

- `kuruf.svg` — icono principal 256×256 (escudo teal degradado sobre cuadrado
  `#0F172A` redondeado, con una "K" ámbar).
- `kuruf-symbolic.svg` — variante monocroma con `currentColor` para bandejas y
  temas que recolorean iconos simbólicos.
- `kuruf-16.png`, `kuruf-32.png`, `kuruf-48.png`, `kuruf-128.png`,
  `kuruf-256.png` — PNG RGBA de 8 bits con supersampling (4× hasta 128 px, 3× a
  256 px).

Regenerar:

```sh
python3 chromium/overlay/tools/generate-icons.py
# o a otro directorio:
python3 chromium/overlay/tools/generate-icons.py --out /tmp/kuruf-icons
```

Tamaños de referencia (bytes): ver `scripts/verify-fork.py` o el reporte del
agente D. Los PNG son pequeños a propósito (paleta plana + zlib nivel 9).

Estos PNG/SVG son la fuente de `chromium/overlay/tools/generate-branding.py`,
que genera los recursos de `chromium/overlay/theme/` que
`scripts/apply-branding.py` copia al árbol de Chromium (mecanismo oficial de
branding por args GN; ver `chromium/overlay/README.md`). Los archivos de este
directorio no se modifican ni se copian directamente a `src/`.
