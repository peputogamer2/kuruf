// SPDX-License-Identifier: GPL-3.0-or-later
// Kürüf — preferencias de perfil para LibreWolf/Firefox (user.js)
// Se copia al perfil de Kürüf; LibreWolf ya aplica su propia base privada
// (librewolf.cfg + policies.json). Aquí fijamos lo que necesita el Kit.

// --- UI personalizada y confianza en el CA de Kürüf (almacén del sistema)
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);
user_pref("security.enterprise_roots.enabled", true);

// --- Búsqueda: sin sugerencias (menos peticiones de fondo) y sin patrocinados
user_pref("browser.search.suggest.enabled", false);
user_pref("browser.urlbar.suggest.searches", false);
user_pref("browser.urlbar.suggest.topsites", false);
user_pref("browser.urlbar.suggest.trending", false);
user_pref("browser.urlbar.suggest.recentsearches", false);

// --- Nueva pestaña limpia: sin historias, clima, patrocinados ni accesos
user_pref("browser.newtabpage.activity-stream.showSponsored", false);
user_pref("browser.newtabpage.activity-stream.showSponsoredTopSites", false);
user_pref("browser.newtabpage.activity-stream.feeds.topsites", false);
user_pref("browser.newtabpage.activity-stream.feeds.section.topstories", false);
user_pref("browser.newtabpage.activity-stream.showWeather", false);
user_pref("browser.newtabpage.activity-stream.showSearch", true);

// --- Primer arranque sin pantallas de bienvenida ni avisos
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("startup.homepage_welcome_url", "");
user_pref("startup.homepage_welcome_url.additional", "");
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.tabs.warnOnClose", true);

// --- Privacidad reforzada (complementa a LibreWolf y al portero de Kürüf)
user_pref("privacy.globalprivacycontrol.enabled", true);
user_pref("privacy.globalprivacycontrol.functionality.enabled", true);
user_pref("privacy.trackingprotection.enabled", true);
user_pref("privacy.trackingprotection.socialtracking.enabled", true);
user_pref("privacy.partition.network_state", true);
user_pref("privacy.spoof_english", 0);
user_pref("network.cookie.cookieBehavior", 5);
user_pref("network.http.referer.XOriginPolicy", 2);
user_pref("network.http.referer.XOriginTrimmingPolicy", 2);
user_pref("browser.send_pings", false);
user_pref("beacon.enabled", false);
user_pref("geo.enabled", false);
user_pref("dom.battery.enabled", false);

// --- Cuentas y servicios de Mozilla fuera (Kürüf no tiene nube ni sync)
user_pref("identity.fxaccounts.enabled", false);
user_pref("browser.accounts.enabled", false);
