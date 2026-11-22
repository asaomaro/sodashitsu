import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export interface PreviewTarget {
  workspace_id: UUID;
  pane_id: UUID;
  run_id: UUID;
}

export interface PreviewApp extends PreviewTarget {
  id: UUID;
  generation: UUID;
  name: string;
  port: number;
  state: 'registered' | 'stopped';
}

export interface PreviewOffer {
  request_id: UUID;
  app: PreviewApp;
  status: 'ready' | 'view_opened';
}

export interface PreviewEndpoint {
  request_id: UUID;
  origin: string;
  url: string;
  expires_at_ms: number;
}

export interface PreviewView {
  viewer_id: UUID;
  request_id: UUID;
}

export interface PreviewRemoteView {
  machine_id: UUID;
  scope_id: UUID;
  connection_id: UUID;
  view_id: UUID;
}

export interface PreviewHelperProbe {
  id: UUID;
  origin: string;
  url: string;
}

export interface PreviewHelperProof {
  id: UUID;
  secret: string;
}

export type PreviewMethod =
  | 'preview_register' | 'preview_list' | 'preview_prepare' | 'preview_cancel_prepare'
  | 'preview_offer_list' | 'preview_offer_get' | 'preview_view_readiness'
  | 'preview_view_accept' | 'preview_view_close';

export type PreviewHelperMethod =
  | 'preview_helper_bind' | 'preview_helper_probe' | 'preview_helper_start' | 'preview_helper_stop';

export function previewRemoteView(value: PreviewRemoteView): PreviewRemoteView {
  return {
    machine_id: uuid(value.machine_id), scope_id: uuid(value.scope_id),
    connection_id: uuid(value.connection_id), view_id: uuid(value.view_id),
  };
}

export function previewBinding(value: unknown): string {
  const binding = text(value, 43);
  // A 32-byte unpadded base64url value uses only the upper four bits of its last symbol.
  if (!/^[A-Za-z0-9_-]{42}[AEIMQUYcgkosw048]$/.test(binding)) throw new ProtocolError();
  return binding;
}

export function previewHelperProof(value: unknown): PreviewHelperProof {
  const record = object(value, ['id', 'secret']);
  return { id: uuid(record.id), secret: previewBinding(record.secret) };
}

export function previewHelperProbe(value: unknown): PreviewHelperProbe {
  const record = object(value, ['id', 'origin', 'url']);
  const origin = previewLoopbackOrigin(record.origin), url = text(record.url, 100);
  if (url !== origin + '/probe') throw new ProtocolError();
  return { id: uuid(record.id), origin, url };
}

export function previewTarget({ workspace_id, pane_id, run_id }: PreviewTarget): PreviewTarget {
  return { workspace_id: uuid(workspace_id), pane_id: uuid(pane_id), run_id: uuid(run_id) };
}

export function previewView({ viewer_id, request_id }: PreviewView): PreviewView {
  return { viewer_id: uuid(viewer_id), request_id: uuid(request_id) };
}

export function previewName(value: unknown): string {
  const name = text(value, 320);
  if (!name.length || name.length > 80 || name.trim() !== name) throw new ProtocolError();
  return name;
}

function checkTarget(expected: PreviewTarget, app: PreviewApp): PreviewApp {
  if (app.workspace_id !== expected.workspace_id || app.pane_id !== expected.pane_id || app.run_id !== expected.run_id) {
    throw new ProtocolError();
  }
  return app;
}

function previewApp(value: unknown, target: PreviewTarget): PreviewApp {
  const record = object(value, ['workspace_id', 'pane_id', 'run_id', 'id', 'generation', 'name', 'port', 'state']);
  const state = record.state;
  if (state !== 'registered' && state !== 'stopped') throw new ProtocolError();
  return checkTarget(target, {
    workspace_id: uuid(record.workspace_id), pane_id: uuid(record.pane_id), run_id: uuid(record.run_id),
    id: uuid(record.id), generation: uuid(record.generation), name: previewName(record.name),
    port: integer(record.port, 1, 65535), state,
  });
}

export function previewRegistered(value: unknown, target: PreviewTarget): PreviewApp {
  const app = previewApp(object(value, ['app']).app, target);
  if (app.state !== 'registered') throw new ProtocolError();
  return app;
}

export function previewApps(value: unknown, target: PreviewTarget): PreviewApp[] {
  const items = object(value, ['apps']).apps;
  if (!Array.isArray(items) || items.length > 8) throw new ProtocolError();
  const apps = items.map(item => previewApp(item, target));
  if (new Set(apps.map(app => app.id)).size !== apps.length) throw new ProtocolError();
  return apps;
}

export function previewOffers(value: unknown, target: PreviewTarget): PreviewOffer[] {
  const items = object(value, ['offers']).offers;
  if (!Array.isArray(items) || items.length > 16) throw new ProtocolError();
  const offers = items.map(item => {
    const row = object(item, ['request_id', 'app', 'status']);
    if (row.status !== 'ready' && row.status !== 'view_opened') throw new ProtocolError();
    return { request_id: uuid(row.request_id), app: previewApp(row.app, target), status: row.status } as PreviewOffer;
  });
  if (new Set(offers.map(offer => offer.request_id)).size !== offers.length) throw new ProtocolError();
  return offers;
}

export function previewEndpoint(value: unknown, request: UUID): PreviewEndpoint {
  const record = object(value, ['request_id', 'origin', 'url', 'expires_at_ms']);
  const request_id = uuid(record.request_id);
  const origin = previewLoopbackOrigin(record.origin);
  const url = text(record.url, 180);
  const expires_at_ms = integer(record.expires_at_ms, 1, Number.MAX_SAFE_INTEGER);
  const prefix = origin + '/.soda-preview/bootstrap#';
  if (request_id !== request ||
      !url.startsWith(prefix) || !/^[A-Za-z0-9_-]{43}$/.test(url.slice(prefix.length))) {
    throw new ProtocolError();
  }
  return { request_id, origin, url, expires_at_ms };
}

function previewLoopbackOrigin(value: unknown): string {
  const origin = text(value, 80);
  const endpoint = /^http:\/\/p[0-9a-f]{32}\.localhost:([1-9][0-9]{0,4})$/.exec(origin);
  if (!endpoint || endpoint[0] !== origin || Number(endpoint[1]) === 80 || Number(endpoint[1]) > 65535) {
    throw new ProtocolError();
  }
  return origin;
}

export function previewFlag(value: unknown, key: 'read' | 'removed'): boolean {
  const flag = object(value, [key])[key];
  if (typeof flag !== 'boolean') throw new ProtocolError();
  return flag;
}

export function previewAccepted(value: unknown, request: UUID): void {
  const record = object(value, ['request_id', 'status']);
  if (uuid(record.request_id) !== request || record.status !== 'view_opened') throw new ProtocolError();
}
