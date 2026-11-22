import { object } from './protocol';
import { previewHelperProbe, previewHelperProof, type PreviewHelperProbe, type PreviewHelperProof } from './preview';

export function readPreviewHelperProof(probe: PreviewHelperProbe, signal: AbortSignal): Promise<PreviewHelperProof> {
  const locator = previewHelperProbe(probe);
  return new Promise((resolve, reject) => {
    const frame = document.createElement('iframe');
    frame.hidden = true;
    frame.tabIndex = -1;
    frame.setAttribute('data-preview-helper-probe', '');
    frame.setAttribute('sandbox', 'allow-scripts allow-same-origin');
    frame.referrerPolicy = 'no-referrer';
    frame.allow = `local-network-access ${locator.origin}; local-network ${locator.origin}; loopback-network ${locator.origin}`;
    const deadline = performance.now() + 25_000;

    function finish(): void {
      clearTimeout(timer);
      window.removeEventListener('message', message);
      signal.removeEventListener('abort', abort);
      frame.remove();
    }

    function abort(): void {
      finish();
      reject(new DOMException('Preview helper confirmation cancelled', 'AbortError'));
    }

    function timedOut(): void {
      finish();
      reject(new DOMException('Preview helper confirmation timed out', 'TimeoutError'));
    }

    function message(event: MessageEvent): void {
      if (signal.aborted || event.origin !== locator.origin ||
          !frame.contentWindow || event.source !== frame.contentWindow) return;
      if (performance.now() >= deadline) {
        timedOut();
        return;
      }
      let proof: PreviewHelperProof;
      try {
        const packet = object(event.data, ['type', 'id', 'secret']);
        if (packet.type !== 'soda-preview-helper-probe') return;
        proof = previewHelperProof({ id: packet.id, secret: packet.secret });
      } catch {
        return;
      }
      if (proof.id !== locator.id) return;
      finish();
      resolve(proof);
    }

    const timer = setTimeout(timedOut, 25_000);
    window.addEventListener('message', message);
    signal.addEventListener('abort', abort, { once: true });
    if (signal.aborted) {
      abort();
      return;
    }
    frame.src = locator.url;
    document.body.append(frame);
  });
}
