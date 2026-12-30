# Políticas de Kürüf (capa de ejemplo para Chromium 159)

Estas plantillas configuran el navegador (aún sin marca Kürüf aplicada al binario)
para que use el proxy local de Kürüf (`kuruf-proxy` en `http://127.0.0.1:8787`),
refuercen la des-Googlificación y permitan instalar una futura extensión de
compañía. **Son ejemplos**: revísalos antes de desplegarlos en producción.

Todos los nombres y valores se verificaron contra las definiciones de políticas
del tag `159.0.8154.112`:

- `components/policy/resources/templates/policy_definitions/`
- `components/policy/core/common/policy_paths.cc`

## Archivos

| Archivo | Plataforma | Notas |
|---|---|---|
| `policies.json` | Linux (y macOS con plist gestionado) | **Recomendado.** Usa `ProxySettings` (moderno). |
| `policies-legacy-proxy.json` | Linux | Variante con `ProxyMode`/`ProxyServer`/`ProxyBypassList` (deprecados en 159, pero aún funcionales). |
| `policies-windows.reg.template` | Windows | Plantilla `.reg` para `HKLM\SOFTWARE\Policies\Chromium`. |

## Dónde se instalan

- **Linux (build Chromium sin marca Google):**
  `/etc/chromium/policies/managed/kuruf.json` (directorio base `/etc/chromium/policies`,
  ver `components/policy/core/common/policy_paths.cc:21`; la subcarpeta `managed`
  es la de políticas obligatorias y `recommended` la de recomendadas).
  Comprobar después en `chrome://policy`.
- **Windows:** clave `HKLM\SOFTWARE\Policies\Chromium` (requiere administrador).
  El archivo `.reg` se importa con `reg import`. En Windows los valores de tipo
  diccionario (`ProxySettings`, `ExtensionSettings`) se guardan como una cadena
  REG_SZ con JSON (así lo lee Chromium). `ExtensionInstallForcelist` es
  REG_MULTI_SZ y por eso no se incluye en el `.reg`: se usa `ExtensionSettings`,
  que la sustituye y además permite `toolbar_pin`.
- **macOS:** no soportado en esta ola; se gestionaría con un plist de
  `Managed Preferences`. No verificado.

> **Aviso de marca:** estas rutas son las del Chromium sin marca Google
> (`is_chrome_branded=false`), que es lo que construye Kürüf hoy. Si en el futuro
> se cambia el nombre de producto en el binario, hay que volver a verificar las
> rutas de políticas (Linux y Windows) contra el código.

## Por qué `ProxySettings` y no `ProxyMode`/`ProxyServer`/`ProxyBypassList`

En Chromium 159 los tres archivos `policy_definitions/Proxy/ProxyMode.yaml`,
`ProxyServer.yaml` y `ProxyBypassList.yaml` llevan `deprecated: true` y remiten a
`ProxySettings`. `policy_definitions/Miscellaneous/ProxySettings.yaml` define un
único diccionario con los campos `ProxyMode`, `ProxyServer`, `ProxyBypassList`,
`ProxyPacUrl`, `ProxyPacMandatory` y `ProxyServerMode` (deprecado). Si
`ProxySettings` está presente, las claves antiguas se ignoran.

Por eso `policies.json` usa:

```json
"ProxySettings": {
  "ProxyMode": "fixed_servers",
  "ProxyServer": "http://127.0.0.1:8787",
  "ProxyBypassList": "localhost,127.0.0.1,[::1],<local>"
}
```

`policies-legacy-proxy.json` conserva la terna antigua por compatibilidad con
herramientas que la esperen. **No cargues los dos archivos a la vez** (el
resultado sería redundante; `ProxySettings` gana). Cuando el escudo nativo en
Rust sustituya al proxy MITM (integración FFI futura), elimina la política de
proxy.

## Políticas incluidas y verificación

| Política | Valor | Tipo | Fuente verificada (tag 159.0.8154.112) |
|---|---|---|---|
| `ProxySettings` | `{ProxyMode: fixed_servers, ProxyServer: http://127.0.0.1:8787, ProxyBypassList: ...}` | dict | `Miscellaneous/ProxySettings.yaml` |
| `ExtensionInstallForcelist` | `["<id>;<update_url>"]` | lista de strings | `Extensions/ExtensionInstallForcelist.yaml` |
| `ExtensionSettings` | `{"<id>": {installation_mode: force_installed, update_url, toolbar_pin: force_pinned}, "*": {installation_mode: allowed}}` | dict | `Extensions/ExtensionSettings.yaml` |
| `MetricsReportingEnabled` | `false` | bool | `Miscellaneous/MetricsReportingEnabled.yaml` |
| `SafeBrowsingProtectionLevel` | `0` (`NoProtection`) | int enum 0/1/2 | `SafeBrowsing/SafeBrowsingProtectionLevel.yaml` |
| `SafeBrowsingEnabled` | `false` | bool | `SafeBrowsing/SafeBrowsingEnabled.yaml` |
| `BackgroundModeEnabled` | `false` | bool | `Miscellaneous/BackgroundModeEnabled.yaml` |
| `SyncDisabled` | `true` | bool | `Miscellaneous/SyncDisabled.yaml` |
| `BrowserSignin` | `0` (`Disable`) | int enum 0/1/2 | `Miscellaneous/BrowserSignin.yaml` |
| `SearchSuggestEnabled` | `false` | bool | `Miscellaneous/SearchSuggestEnabled.yaml` |
| `UrlKeyedAnonymizedDataCollectionEnabled` | `false` | bool | `Miscellaneous/UrlKeyedAnonymizedDataCollectionEnabled.yaml` |
| `NetworkPredictionOptions` | `2` (`NetworkPredictionNever`) | int enum 0/2 | `Miscellaneous/NetworkPredictionOptions.yaml` |
| `WebRtcIPHandling` | `disable_non_proxied_udp` | string enum | `WebRtc/WebRtcIPHandling.yaml` |
| `ChromeVariations` | `2` (`VariationsDisabled`) | int enum 0/1/2 | `Miscellaneous/ChromeVariations.yaml` |
| `BuiltInDnsClientEnabled` | `false` | bool | `Miscellaneous/BuiltInDnsClientEnabled.yaml` |
| `DnsOverHttpsMode` | `off` | string enum off/automatic/secure | `Miscellaneous/DnsOverHttpsMode.yaml` |
| `UserFeedbackAllowed` | `false` | bool | `Miscellaneous/UserFeedbackAllowed.yaml` |
| `PromotionalTabsEnabled` | `false` | bool | `Miscellaneous/PromotionalTabsEnabled.yaml` |
| `PasswordManagerEnabled` | `false` | bool | `PasswordManager/PasswordManagerEnabled.yaml` |
| `AutofillAddressEnabled` | `false` | bool | `Miscellaneous/AutofillAddressEnabled.yaml` |
| `AutofillCreditCardEnabled` | `false` | bool | `Miscellaneous/AutofillCreditCardEnabled.yaml` |

Plantilla `.reg`: los booleanos se escriben como `dword:00000000`/`dword:00000001`
y los enums enteros como DWORD; las cadenas como `"..."`. `ProxySettings` y
`ExtensionSettings` van como REG_SZ con JSON escapado.

### Matices importantes

- **La extensión es un marcador de posición.** `abcdefghijklmnopabcdefghijklmnop`
  es un ID de ejemplo válido (32 letras `a`-`p`) y
  `https://updates.kuruf.example/companion/update.xml` usa el TLD reservado
  `.example`. Hay que sustituirlos por la extensión real de Kürüf y su manifiesto
  de actualización (`update.xml` propio; no se usa la Chrome Web Store).
- **Restricción de Windows/macOS para instalación forzosa:** según la propia
  definición de `ExtensionInstallForcelist`, fuera de la Chrome Web Store solo se
  pueden forzar extensiones en Windows si el equipo está unido a Active Directory,
  a Azure AD o inscrito en Chrome Enterprise Core; en macOS hace falta MDM/dominio.
  En Linux no aplica esa restricción. No se ha probado en un dominio real.
- **`ExtensionInstallForcelist` y `ExtensionSettings` a la vez:** la definición de
  `ExtensionSettings` dice que esta última prevalece sobre las políticas antiguas
  para el mismo ID. Se incluyen ambas porque el brief pedía la lista de forzadas y
  el diccionario; si se quiere simplificar, basta con `ExtensionSettings`.
- **Safe Browsing:** en Kürüf ya está desactivado en compilación
  (`safe_browsing_mode=0` + parches de ungoogled); estas políticas son defensa en
  profundidad para builds que no lo tuvieran. En un build con `safe_browsing_mode=0`
  la política puede aparecer como no soportada en `chrome://policy`; es esperable.
- **`ChromeVariations: 2`** desactiva todas las variaciones de servidor. La
  documentación de Chromium advierte que así tampoco se reciben arreglos críticos
  de seguridad por esa vía; es coherente con `disable_fieldtrial_testing_config=true`
  y con el bloqueo de field trials de ungoogled.
- **`PasswordManagerEnabled`/`Autofill*`: `false`** es una decisión de privacidad de
  ejemplo (evita guardar contraseñas/tarjetas en el perfil); no es obligatoria.
- **`WebRtcIPHandling: disable_non_proxied_udp`** evita fugas de IP por UDP fuera
  del proxy, pero puede degradar/reducir la conectividad WebRTC (voz/vídeo).
- **Validez del JSON:** los dos `.json` se validan con `json.load` en
  `scripts/verify-fork.py`. La validez semántica frente al schema de políticas no
  se ha podido comprobar con el validador oficial de Chromium (requiere el árbol
  completo y herramientas de compilación).
