// The port belongs to the original opaque document, even if its WindowProxy
// is later reused by a navigation.
(function () {
  'use strict';
  window.sodaQuestionViewer = function (mode, draw) {
    const nonce = location.hash.slice(1);
    if (!/^[0-9a-f-]{36}$/.test(nonce) || window === parent) return;
    const channel = new MessageChannel();
    const port = channel.port1;
    const send = port.postMessage.bind(port);
    const add = window.addEventListener.bind(window);
    const close = port.close.bind(port);
    let viewed = false;
    let retired = false;

    function key(event) {
      if (!event.isTrusted || event.isComposing) return;
      let action;
      if (event.key === 'Escape') action = 'escape';
      if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) action = 'focus';
      if (event.altKey && event.key === 'PageUp') action = 'prev';
      if (event.altKey && event.key === 'PageDown') action = 'next';
      if (!action) return;
      event.preventDefault();
      send({ type: 'key', action });
    }

    function retire() {
      retired = true;
      send({ type: 'retired' });
      close();
    }

    function listen() {
      add('pagehide', retire, { once: true });
      add('keydown', key, true);
    }

    listen();
    port.onmessage = async function (event) {
      const value = event.data;
      if (retired || !value) return;
      if (viewed) {
        if (value.type === 'document-probe' && typeof value.probe === 'string' && value.probe.length === 36) {
          send({ type: 'document-proof', probe: value.probe });
        }
        return;
      }
      if (value.type !== 'render' || typeof value.source !== 'string' ||
          value.source.length > 8 * 1024 * 1024 || typeof value.dark !== 'boolean') return;
      viewed = true;
      try {
        const pending = draw(value);
        // document.open in the HTML driver removes the original listeners.
        if (mode === 'html') listen();
        await pending;
        send({ type: 'rendered' });
      } catch {
        send({ type: 'failed' });
      }
    };

    parent.postMessage({ type: 'soda.question.viewer', nonce, mode }, '*', [channel.port2]);
  };
})();
