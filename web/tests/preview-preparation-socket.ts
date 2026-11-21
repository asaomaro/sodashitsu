import type { Page } from '@playwright/test';

interface Reply {
  result?: {
    request_id?: string; viewer_id?: string; helper_id?: string; apps?: App[];
    job?: { request_id: string; app: App } | null;
  };
  error?: { code: string };
  closed?: true;
}

export interface App {
  id: string;
  generation: string;
  name: string;
}

type BrowserSockets = Window & { previewFixtureSockets?: Record<string, WebSocket> };

export async function previewSocket(page: Page, url: string, key: string) {
  await page.evaluate(({ url, key }) => new Promise<void>((resolve, reject) => {
    const state = window as BrowserSockets;
    const socket = new WebSocket(url, 'soda.v1');
    (state.previewFixtureSockets ??= {})[key] = socket;
    socket.addEventListener('message', event => {
      if (JSON.parse(String(event.data)).event === 'welcome') resolve();
    });
    socket.addEventListener('close', () => reject(new Error(`preview socket closed before welcome: ${key}`)), { once: true });
  }), { url, key });

  let id = 0;
  return {
    call(method: string, params: unknown) {
      return page.evaluate(({ key, id, method, params }) => new Promise<Reply>((resolve, reject) => {
        const socket = (window as BrowserSockets).previewFixtureSockets![key];
        if (socket.readyState !== WebSocket.OPEN) {
          reject(new Error(`preview socket already closed: ${key}`));
          return;
        }
        const closed = () => {
          socket.removeEventListener('message', receive);
          resolve({ closed: true });
        };
        const receive = (event: MessageEvent) => {
          const reply = JSON.parse(String(event.data));
          if (reply.id !== id) return;
          socket.removeEventListener('close', closed);
          socket.removeEventListener('message', receive);
          resolve(reply);
        };
        socket.addEventListener('close', closed, { once: true });
        socket.addEventListener('message', receive);
        socket.send(JSON.stringify({ id, method, params }));
      }), { key, id: ++id, method, params });
    },
    close() {
      return page.evaluate(key => (window as BrowserSockets).previewFixtureSockets![key].close(), key);
    },
  };
}
