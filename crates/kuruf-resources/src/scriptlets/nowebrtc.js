// SPDX-License-Identifier: GPL-3.0-or-later
// nowebrtc: anula RTCPeerConnection (estándar, webkit y moz).
try {
  var names = ['RTCPeerConnection', 'webkitRTCPeerConnection', 'mozRTCPeerConnection'];
  for (var i = 0; i < names.length; i++) {
    try {
      Object.defineProperty(window, names[i], { value: undefined, writable: true, configurable: true, enumerable: false });
    } catch (e) {
      try { window[names[i]] = undefined; } catch (e2) {}
    }
  }
} catch (e) {}
