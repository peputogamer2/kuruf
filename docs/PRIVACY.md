# Privacidad en Kürüf

Kürüf parte de una regla simple: **el navegador no debe hablar con nadie que el
usuario no haya pedido**. Este documento describe qué hace Kürüf por defecto, qué no
hace y dónde se guardan los datos.

## 1. Cero telemetría, cero red implícita

- Kürüf no tiene telemetría, métricas, crash reporting, «estudios», «experimentos» ni
  actualizaciones automáticas de componentes.
- La UI (`kuruf-ui`) no abre ninguna conexión de red al arrancar ni al navegar en modo
  vista previa: no descarga favicons, fuentes, iconos ni scripts remotos.
- La CLI (`kuruf`) solo usa la red cuando se ejecuta `kuruf lists update` (o una lista
  con URL) y el proxy solo conecta con los orígenes que el navegador le pide.
- El fork de Chromium elimina la pila de servicios de Google (ver
  [`CHROMIUM_FORK.md`](CHROMIUM_FORK.md)).
- El buscador por defecto de la UI es **DuckDuckGo**; nunca Google.

## 2. Valores por defecto (`[privacy]`)

| Ajuste | Default | Efecto |
|---|---|---|
| `enabled` | `true` | Activa toda la capa de privacidad de peticiones |
| `strip_tracking_params` | `true` | Quita `utm_*`, `hsa_*`, `fbclid`, `gclid`, `msclkid`, `mc_cid`, `mtm_*`, `pk_*`… de las URLs |
| `referrer_policy` | `cross-origin-strict` | Mismo sitio: Referer completo; otro sitio: solo origen; `https→http`: sin Referer |
| `send_gpc` | `true` | Añade `Sec-GPC: 1` (Global Privacy Control) y `navigator.globalPrivacyControl = true` |
| `send_dnt` | `false` | Opcional: `DNT: 1` (y elimina un `DNT` entrante si está desactivado) |
| `client_hints` | `minimize` | Quita los client hints de alta entropía (`Sec-CH-UA-Full-Version-List`, `Arch`, `Bitness`, `Model`, `Platform-Version`, `WoW64`, `Form-Factors`); `disable` los quita todos; `allow` no toca |
| `https_upgrade` | `false` | Opcional: sube `http://` a `https://` (nunca en loopback) |
| `strip_tracking_headers` | `true` | Quita `X-Client-Data`, `X-Chrome-Connected`, `X-Chrome-Variations` |
| `hardening_js` | `true` | Inyecta el JS de hardening al inicio del documento |
| `disable_webrtc` | `false` | Opcional: anula `RTCPeerConnection` (puede romper videollamadas) |

Además, el escudo bloquea por defecto con las listas uBO (filters, privacy, badware,
quick-fixes, unbreak), EasyList, EasyPrivacy, Peter Lowe y la lista interna propia
`kuruf-internal`; el filtrado cosmético y los scriptlets están activos. La lista de
malware URLhaus (~40 MB) está en el catálogo pero **desactivada por defecto** para
mantener el arranque ligero; se activa con `kuruf lists enable urlhaus`.

## 3. Cómo se tratan las peticiones

1. **Sitio de confianza** (`filters.trusted_sites` o `@@||sitio^$document`): no se
   bloquea nada; la privacidad de peticiones sí se sigue aplicando.
2. **Privacidad** (`kuruf-privacy`): parámetros de rastreo, Referer, GPC/DNT, client
   hints, cabeceras de Chrome y upgrade HTTPS opcional.
3. **Bloqueo** (`kuruf-adblock`): filtros de red, excepciones, `$important`,
   `$redirect`/`$redirect-rule`, `$csp`, `$removeparam`, `$badfilter`, `$domain`,
   `$denyallow`, `$third-party` con Public Suffix List y **matriz dinámica** por
   origen/destino/tipo (estilo uBlock Origin).
4. **Inyección en páginas** (`Shield::page_injection`): CSS cosmético, runtime de
   selectores procedurales (`:has-text`, `:upward`, `:xpath`, `:matches-css`,
   `:matches-attr`, `:min-text-length`) y scriptlets propios (`set-constant`,
   `abort-on-property-read`, `prevent-fetch`, `nowebrtc`, etc.).

Las reglas `$removeparam` de las listas se aplican después de la privacidad; las
excepciones `@@…$removeparam` y `@@…$csp` se respetan.

## 4. Datos locales

| Dato | Ubicación | Notas |
|---|---|---|
| Configuración | `<data_dir>/config.toml` | TOML legible; por defecto `%APPDATA%\Kuruf` (Windows), `~/.local/share/kuruf` (Linux), `~/Library/Application Support/Kuruf` (macOS) |
| Listas en caché | `<data_dir>/lists/<id>.txt` + `.json` | Escritura atómica; SHA-256 verificado al cargar |
| CA local del proxy | `<data_dir>/ca/ca.pem` y `ca.key` | Solo si se usa el proxy; generada localmente; la clave nunca sale de la máquina |
| Historial de la UI | `<data_dir>/history.json` | Máximo 500 entradas; solo local; se puede borrar desde la UI |
| Perfil del navegador | el que se pase con `--user-data-dir` | Kürüf no sincroniza perfiles |

Kürüf no envía ninguno de estos datos a ningún servidor.

## 5. Límites honestos

- Kürüf **no oculta tu IP** ni es una VPN/Tor. Para eso usa una VPN o Tor junto a
  Kürüf.
- La protección anti-fingerprinting es razonable pero no es una garantía de
  indetectabilidad: GPC, minimización de client hints y WebRTC opcional reducen
  superficie, no eliminan todas las técnicas.
- El proxy local hace MITM de HTTPS con un CA propio para poder filtrar URLs completas
  e inyectar cosmética. Ese CA solo debe instalarse en tu equipo/usuario; quien tenga
  acceso a tu carpeta de datos podría leer el tráfico de tu propia máquina.
- El bloqueo DNS/DoH a nivel de Chromium se configura en el fork/overlay; el proxy
  usa el resolver del sistema para conectar con los orígenes.
- Las listas externas tienen sus propias licencias y fuentes (ver `NOTICE`).
