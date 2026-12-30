/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * kuruf.h — ABI C de Kürüf Shield (crates/kuruf-ffi).
 *
 * Todas las cadenas son UTF-8 terminadas en NUL y propiedad del llamador cuando se
 * devuelven como `char *` (liberar con kuruf_string_free). Las funciones que devuelven
 * `char *` nunca devuelven NULL salvo error irrecuperable de asignación; los errores
 * de entrada se comunican como JSON {"error":"..."}.
 */
#ifndef KURUF_H
#define KURUF_H

#ifdef __cplusplus
extern "C" {
#endif

typedef struct KurufShield KurufShield;

/* Versión de Kürüf (cadena estática, no liberar). */
const char *kuruf_version(void);

/* Crea el escudo.
 *   config_json : Config de Kürüf en JSON (mismas claves que el TOML); NULL o "" = defaults.
 *   lists_json  : JSON [{"id":"...","text":"..."}] ; NULL o "" = sin listas externas
 *                 (la lista interna kuruf-internal siempre se añade si falta).
 * Devuelve NULL si la configuración no es válida. Liberar con kuruf_shield_free. */
KurufShield *kuruf_shield_new(const char *config_json, const char *lists_json);
void kuruf_shield_free(KurufShield *shield);

/* Evalúa una petición. request_json:
 *   {"url":"https://...","document_url":"https://..."|null,
 *    "request_type":"script","method":"GET",
 *    "headers":[["Nombre","valor"],...] | {"Nombre":"valor"}}
 * Devuelve JSON de ShieldVerdict (action, url, headers, csp, redirect, matched,
 * blocked_by, trusted_site, changes) o {"error":"..."}. */
char *kuruf_shield_check(KurufShield *shield, const char *request_json);

/* Plan de inyección para una página: JSON de PageInjection {css, js, trusted, counts,
 * html_filters}. page_url es la URL del documento. */
char *kuruf_shield_page_injection(KurufShield *shield, const char *page_url);

/* Estadísticas acumuladas: JSON de ShieldStats. */
char *kuruf_shield_stats(KurufShield *shield);
void kuruf_shield_reset_stats(KurufShield *shield);

/* Reemplaza la matriz dinámica con reglas en formato "My rules" de uBO.
 * Devuelve JSON {"results":[{"ok":true,"rule":{...}}|{"ok":false,"error":"..."}]}. */
char *kuruf_shield_set_dynamic_rules(KurufShield *shield, const char *rules_text);

/* Reglas dinámicas activas: JSON [{"from":...,"to":...,"kind":"...","action":"..."}]. */
char *kuruf_shield_dynamic_rules(KurufShield *shield);

/* Libera cualquier cadena devuelta por la ABI. */
void kuruf_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif /* KURUF_H */
