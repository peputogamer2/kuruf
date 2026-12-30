// SPDX-License-Identifier: GPL-3.0-or-later
// json-prune(propsToRemove, requiredProps?): elimina propiedades de las rutas
// indicadas (separadas por espacios, notación de puntos; `-` o `[]` recorren
// todos los elementos de un array) de JSON.parse y Response.prototype.json.
var raw = a || [];
var removeSpec = raw.length > 0 && raw[0] != null ? String(raw[0]) : '';
var requiredSpec = raw.length > 1 && raw[1] != null ? String(raw[1]) : '';
var splitPaths = function (spec) {
  var tokens = spec.trim().split(/\s+/);
  var out = [];
  for (var i = 0; i < tokens.length; i++) {
    if (!tokens[i]) continue;
    var segs = tokens[i].split('.').filter(function (s) { return s.length > 0; });
    if (segs.length > 0) out.push(segs);
  }
  return out;
};
var removePaths = splitPaths(removeSpec);
var requiredPaths = splitPaths(requiredSpec);
if (removePaths.length > 0) {
  var isWild = function (seg) { return seg === '-' || seg === '[]'; };
  var arrayIndex = function (seg) {
    if (!/^\d+$/.test(seg)) return -1;
    return Number(seg);
  };
  var hasPath = function (obj, path) {
    var cur = obj;
    for (var i = 0; i < path.length; i++) {
      if (cur === null || cur === undefined || typeof cur !== 'object') return false;
      var seg = path[i];
      if (Array.isArray(cur)) {
        var idx = arrayIndex(seg);
        if (idx < 0 || idx >= cur.length) return false;
        cur = cur[idx];
      } else {
        if (!Object.prototype.hasOwnProperty.call(cur, seg)) return false;
        cur = cur[seg];
      }
    }
    return true;
  };
  var requirementsMet = function (obj) {
    for (var i = 0; i < requiredPaths.length; i++) {
      if (!hasPath(obj, requiredPaths[i])) return false;
    }
    return true;
  };
  var walkPrune = function (node, path, i) {
    if (node === null || node === undefined || typeof node !== 'object') return;
    var seg = path[i];
    var isLast = i === path.length - 1;
    if (Array.isArray(node) && isWild(seg)) {
      if (isLast) { node.length = 0; return; }
      var copy = node.slice();
      for (var k = 0; k < copy.length; k++) walkPrune(copy[k], path, i + 1);
      return;
    }
    if (Array.isArray(node)) {
      var idx = arrayIndex(seg);
      if (idx < 0 || idx >= node.length) return;
      if (isLast) { node.splice(idx, 1); return; }
      walkPrune(node[idx], path, i + 1);
      return;
    }
    if (!Object.prototype.hasOwnProperty.call(node, seg)) return;
    if (isLast) { delete node[seg]; return; }
    walkPrune(node[seg], path, i + 1);
  };
  var prune = function (data) {
    if (data === null || typeof data !== 'object') return data;
    try {
      if (!requirementsMet(data)) return data;
      for (var i = 0; i < removePaths.length; i++) walkPrune(data, removePaths[i], 0);
    } catch (e) {}
    return data;
  };
  try {
    var origParse = JSON.parse;
    if (typeof origParse === 'function') {
      var wrappedParse = function () {
        var result = origParse.apply(JSON, arguments);
        return prune(result);
      };
      JSON.parse = wrappedParse;
    }
  } catch (e) {}
  try {
    if (typeof Response === 'function' && Response.prototype && typeof Response.prototype.json === 'function') {
      var origJson = Response.prototype.json;
      Response.prototype.json = function () {
        var p = origJson.apply(this, arguments);
        return Promise.resolve(p).then(function (data) { return prune(data); });
      };
    }
  } catch (e) {}
}
