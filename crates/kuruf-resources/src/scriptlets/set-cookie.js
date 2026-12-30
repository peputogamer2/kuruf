// SPDX-License-Identifier: GPL-3.0-or-later
// set-cookie(cookie): escribe la cookie indicada una vez (document-start).
var raw = a || [];
var cookie = raw.length > 0 && raw[0] != null ? String(raw[0]) : '';
if (cookie !== '') {
  try { document.cookie = cookie; } catch (e) {}
}
