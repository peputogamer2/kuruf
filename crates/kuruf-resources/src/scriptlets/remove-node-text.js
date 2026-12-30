// SPDX-License-Identifier: GPL-3.0-or-later
// remove-node-text(nodeName, text): elimina los nodos de texto que coinciden con
// `text` (regex /.../ o subcadena) dentro de elementos que casan con `nodeName`
// (etiqueta o selector CSS; vacío o `*` = cualquier elemento).
var raw = a || [];
var nodeName = raw.length > 0 && raw[0] != null ? String(raw[0]).trim() : '';
var textArg = raw.length > 1 && raw[1] != null ? String(raw[1]) : '';
if (textArg !== '') {
  var selector = nodeName === '' || nodeName === '*' ? '*' : nodeName;
  var re = null;
  try {
    var t = textArg.trim();
    if (t.length >= 2 && t.charAt(0) === '/' && t.lastIndexOf('/') > 0) {
      var last = t.lastIndexOf('/');
      var flags = t.slice(last + 1);
      if (/^[dgimsuvy]*$/.test(flags)) re = new RegExp(t.slice(1, last), flags);
    }
  } catch (e) { re = null; }
  var matchText = function (text) {
    if (textArg === '*' || textArg === '') return true;
    if (re) { re.lastIndex = 0; return re.test(text); }
    return text.toLowerCase().indexOf(textArg.toLowerCase()) !== -1;
  };
  var parentAllowed = function (parent) {
    if (!parent || parent.nodeType !== 1) return false;
    if (selector === '*') return true;
    try {
      if (typeof parent.matches === 'function') return parent.matches(selector);
      return parent.nodeName.toLowerCase() === selector.toLowerCase();
    } catch (e) { return false; }
  };
  var checkTextNode = function (node) {
    try {
      if (!node || node.nodeType !== 3) return false;
      var val = node.nodeValue || '';
      if (!val || !matchText(val)) return false;
      var parent = node.parentNode;
      if (!parentAllowed(parent)) return false;
      parent.removeChild(node);
      return true;
    } catch (e) { return false; }
  };
  var processRoot = function (root) {
    try {
      if (!root) return;
      var doc = root.ownerDocument || root;
      if (!doc || typeof doc.createTreeWalker !== 'function') return;
      var walker = doc.createTreeWalker(root, 4, null, false);
      var hits = [];
      var n = walker.nextNode();
      while (n) {
        var val = n.nodeValue || '';
        if (val && matchText(val) && parentAllowed(n.parentNode)) hits.push(n);
        n = walker.nextNode();
      }
      for (var i = 0; i < hits.length; i++) {
        try { if (hits[i].parentNode) hits[i].parentNode.removeChild(hits[i]); } catch (e) {}
      }
    } catch (e) {}
  };
  var processNode = function (node) {
    if (!node) return;
    if (node.nodeType === 3) { checkTextNode(node); }
    else if (node.nodeType === 1) { processRoot(node); }
  };
  try {
    var MO = window.MutationObserver || (typeof MutationObserver === 'function' ? MutationObserver : null);
    if (MO) {
      var observer = new MO(function (mutations) {
        for (var i = 0; i < mutations.length; i++) {
          var m = mutations[i];
          if (m.type === 'characterData') { checkTextNode(m.target); }
          else if (m.addedNodes) {
            for (var j = 0; j < m.addedNodes.length; j++) processNode(m.addedNodes[j]);
          }
        }
      });
      observer.observe(document, { childList: true, subtree: true, characterData: true });
    }
  } catch (e) {}
  try { if (document.documentElement) processRoot(document.documentElement); } catch (e) {}
  try {
    document.addEventListener('DOMContentLoaded', function () {
      try { if (document.documentElement) processRoot(document.documentElement); } catch (e) {}
    }, true);
  } catch (e) {}
}
