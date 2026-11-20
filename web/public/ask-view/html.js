window.sodaQuestionViewer('html', function (value) {
  // CSP connect-src does not cover peer connections in Chromium.
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'mozRTCPeerConnection']) {
    Object.defineProperty(window, name, { value: undefined, configurable: false, writable: false });
  }
  document.open();
  document.write(value.source);
  document.close();
});
