// A component's preview panel: one docked webview per component, showing
// every #[preview] of it, in the toolbar's devices, themes and looks. VS
// Code docks the panels: tabs, splits, other windows (docs/preview.md §4).

import * as vscode from 'vscode';

import { DEFAULT_SETTINGS, PanelSettings, sessionSettings, Variant, variants } from './model';
import { Frame, PreviewServer, ServerState } from './server';

/**
 * A message from the panel's webview (media/panel.js). Its fields depend on
 * `type`; each is checked or passed on as it is.
 */
interface WebviewMessage {
  type?: 'ready' | 'settings' | 'pointer' | 'wheel' | 'back' | 'reveal' | 'refresh';
  /** The variant a pointer, wheel or back message is for. */
  key?: unknown;
  dpr?: unknown;
  settings?: Partial<PanelSettings>;
  kind?: unknown;
  x?: unknown;
  y?: unknown;
  dx?: unknown;
  dy?: unknown;
  file?: unknown;
  line?: unknown;
}

/** What a panel needs from the extension. */
export interface PreviewHost {
  readonly extensionUri: vscode.Uri;
  server(): PreviewServer | undefined;
  nextSession(): number;
  attach(session: number, panel: ComponentPanel): void;
  detach(session: number): void;
  settingsFor(component: string): PanelSettings;
  saveSettings(component: string, settings: PanelSettings): void;
  scale(): number | undefined;
  reveal(file: string, line: number): void;
  refresh(): void;
}

export class ComponentPanel {
  readonly panel: vscode.WebviewPanel;
  private settings: PanelSettings;
  /** Open sessions by variant key, and back. */
  private sessions = new Map<string, number>();
  private keys = new Map<number, string>();
  private shown: Variant[] = [];
  private devicePixelRatio = 2;
  private disposed = false;

  constructor(
    private readonly host: PreviewHost,
    readonly component: string,
    column: vscode.ViewColumn,
    private readonly onDispose: (panel: ComponentPanel) => void,
  ) {
    this.settings = { ...DEFAULT_SETTINGS, ...host.settingsFor(component) };
    const media = vscode.Uri.joinPath(host.extensionUri, 'media');
    this.panel = vscode.window.createWebviewPanel(
      'morpho.component',
      `◧ ${component}`,
      { viewColumn: column, preserveFocus: true },
      { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [media] },
    );
    this.panel.iconPath = vscode.Uri.joinPath(media, 'morpho.svg');
    this.panel.webview.html = this.html(media);
    this.panel.webview.onDidReceiveMessage((m: WebviewMessage) => this.fromWebview(m));
    this.panel.onDidDispose(() => this.dispose());
  }

  reveal(column?: vscode.ViewColumn): void {
    this.panel.reveal(column, true);
  }

  /** The server changed state (built, failed, replaced). */
  update(state: ServerState | undefined, replaced = false): void {
    if (replaced) {
      // The old process took its sessions with it.
      for (const session of this.keys.keys()) this.host.detach(session);
      this.sessions.clear();
      this.keys.clear();
    }
    if (state?.kind === 'ready') this.sync();
    this.post({
      type: 'state',
      status: state?.kind ?? 'building',
      errors: state?.kind === 'failed' ? state.errors : '',
      component: this.component,
      settings: this.settings,
      devices: state?.kind === 'ready' ? state.devices : [],
      variants: this.shown.map((v) => ({
        key: v.key,
        label: v.label,
        file: v.preview.file,
        line: v.preview.line,
      })),
    });
  }

  /** Opens what the toolbar now shows, closes what it no longer does. */
  private sync(): void {
    const server = this.host.server();
    const state = server?.state;
    if (!server || state?.kind !== 'ready') return;
    const previews = state.previews.filter((p) => p.component === this.component);
    this.shown = variants(previews, this.settings);
    const wanted = new Set(this.shown.map((v) => v.key));
    for (const [key, session] of [...this.sessions]) {
      if (!wanted.has(key)) {
        server.send({ cmd: 'close', session });
        this.forget(session);
      }
    }
    const scale = this.host.scale() ?? this.devicePixelRatio;
    for (const v of this.shown) {
      const fields = sessionSettings(v, this.settings, scale);
      const open = this.sessions.get(v.key);
      if (open !== undefined) {
        server.send({ cmd: 'set', session: open, ...fields });
        continue;
      }
      const session = this.host.nextSession();
      this.sessions.set(v.key, session);
      this.keys.set(session, v.key);
      this.host.attach(session, this);
      server.send({ cmd: 'open', session, preview: v.preview.id, ...fields });
    }
  }

  private forget(session: number): void {
    const key = this.keys.get(session);
    if (key !== undefined) this.sessions.delete(key);
    this.keys.delete(session);
    this.host.detach(session);
  }

  frame(frame: Frame): void {
    const key = this.keys.get(frame.session);
    if (key === undefined) return;
    this.post({
      type: 'frame',
      key,
      width: frame.width,
      height: frame.height,
      logical: frame.logical,
      data: frame.data,
    });
  }

  panic(session: number, message: string): void {
    const key = this.keys.get(session);
    if (key !== undefined) this.post({ type: 'panic', key, message });
  }

  private fromWebview(m: WebviewMessage): void {
    const server = this.host.server();
    const session = typeof m.key === 'string' ? this.sessions.get(m.key) : undefined;
    switch (m.type) {
      case 'ready':
        if (typeof m.dpr === 'number' && m.dpr > 0) this.devicePixelRatio = Math.min(4, m.dpr);
        this.update(server?.state);
        break;
      case 'settings':
        this.settings = { ...this.settings, ...m.settings };
        this.host.saveSettings(this.component, this.settings);
        this.update(server?.state);
        break;
      case 'pointer':
        if (session !== undefined) server?.send({ cmd: 'pointer', session, kind: m.kind, x: m.x, y: m.y });
        break;
      case 'wheel':
        if (session !== undefined) server?.send({ cmd: 'wheel', session, x: m.x, y: m.y, dx: m.dx, dy: m.dy });
        break;
      case 'back':
        if (session !== undefined) server?.send({ cmd: 'back', session });
        break;
      case 'reveal':
        if (typeof m.file === 'string' && typeof m.line === 'number') this.host.reveal(m.file, m.line);
        break;
      case 'refresh':
        this.host.refresh();
        break;
    }
  }

  private post(message: Record<string, unknown>): void {
    if (!this.disposed) void this.panel.webview.postMessage(message);
  }

  private html(media: vscode.Uri): string {
    const webview = this.panel.webview;
    const uri = (file: string) => webview.asWebviewUri(vscode.Uri.joinPath(media, file)).toString();
    const nonce = Array.from({ length: 32 }, () => Math.floor(Math.random() * 36).toString(36)).join('');
    return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${webview.cspSource} data:; style-src ${webview.cspSource}; script-src 'nonce-${nonce}';">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<link rel="stylesheet" href="${uri('panel.css')}">
<title>${this.component}</title>
</head>
<body>
<header id="toolbar"></header>
<div id="status"></div>
<main id="grid"></main>
<script nonce="${nonce}" src="${uri('qoi.js')}"></script>
<script nonce="${nonce}" src="${uri('panel.js')}"></script>
</body>
</html>`;
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    const server = this.host.server();
    for (const session of [...this.keys.keys()]) {
      server?.send({ cmd: 'close', session });
      this.forget(session);
    }
    this.onDispose(this);
    this.panel.dispose();
  }
}
