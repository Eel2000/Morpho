// Morpho for VS Code: live previews docked by component, CodeLens on
// #[preview] functions, templates, and running the app on a device
// (docs/preview.md).

import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vscode from 'vscode';

import { listTargets, RunTarget } from './devices';
import { DEFAULT_SETTINGS, findPreviewFunctions, packageName, PanelSettings } from './model';
import { ComponentPanel, PreviewHost } from './panel';
import { PreviewServer, ServerState } from './server';
import { addModule, componentFile, isSnakeCase, pageFile } from './templates';
import { PreviewTree } from './tree';

/** A Morpho app: its package and folder, and how to run Morpho's CLI. */
interface AppInfo {
  name: string;
  dir: string;
  /** `morpho`, or `cargo xtask` inside the Morpho repository. */
  command: string[];
  /** Where to run the command. */
  cwd: string;
}

class Controller implements PreviewHost, vscode.CodeLensProvider {
  private serverProcess?: PreviewServer;
  private app?: AppInfo;
  private readonly panels = new Map<string, ComponentPanel>();
  private readonly sessions = new Map<number, ComponentPanel>();
  private session = 0;
  private refreshTimer?: NodeJS.Timeout;
  readonly output = vscode.window.createOutputChannel('Morpho');
  readonly tree = new PreviewTree(() => this.ensureServer());
  private readonly lensesChanged = new vscode.EventEmitter<void>();
  readonly onDidChangeCodeLenses = this.lensesChanged.event;
  private readonly status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);

  constructor(private readonly context: vscode.ExtensionContext) {
    this.status.command = 'morpho.selectDevice';
    this.showTarget();
  }

  get extensionUri(): vscode.Uri {
    return this.context.extensionUri;
  }

  // ---- The app and its server -------------------------------------------

  /** The Morpho app of the active editor, or the first in the workspace. */
  currentApp(): AppInfo | undefined {
    const file = vscode.window.activeTextEditor?.document.uri;
    const start = file?.scheme === 'file' ? path.dirname(file.fsPath) : undefined;
    const found = (start && findApp(start)) || this.app || firstWorkspaceApp();
    return found;
  }

  server(): PreviewServer | undefined {
    return this.serverProcess;
  }

  /** Starts the server for the current app, if it is not running. */
  ensureServer(): void {
    const app = this.currentApp();
    if (!app) {
      this.tree.update(undefined, undefined);
      return;
    }
    if (this.serverProcess && this.app?.dir === app.dir) return;
    this.app = app;
    this.restart();
  }

  /** Rebuilds: a new server process replaces the old one. */
  restart(): void {
    const app = this.app ?? this.currentApp();
    if (!app) return;
    this.app = app;
    this.serverProcess?.dispose();
    const [command, ...prefix] = app.command;
    const server = new PreviewServer(command, [...prefix, 'preview', '--serve', '--app', app.name], app.cwd);
    this.serverProcess = server;
    this.output.appendLine(`> ${app.command.join(' ')} preview --serve --app ${app.name}`);
    server.on('log', (text: string) => this.output.appendLine(text));
    server.on('state', (state: ServerState) => this.stateChanged(state));
    server.on('frame', (frame) => this.sessions.get(frame.session)?.frame(frame));
    server.on('panic', ({ session, message }) => this.sessions.get(session)?.panic(session, message));
    this.sessions.clear();
    for (const panel of this.panels.values()) panel.update(server.state, true);
    this.tree.update(app.name, server.state);
    server.start();
  }

  private stateChanged(state: ServerState): void {
    this.tree.update(this.app?.name, state);
    for (const panel of this.panels.values()) panel.update(state);
    if (state.kind === 'failed') {
      this.output.appendLine(state.errors);
    }
  }

  refresh(): void {
    this.restart();
  }

  /** Saving a source of the app rebuilds, after a short pause. */
  saved(doc: vscode.TextDocument): void {
    if (!vscode.workspace.getConfiguration('morpho').get<boolean>('preview.refreshOnSave', true)) return;
    if (!this.serverProcess || !this.app) return;
    const file = doc.uri.fsPath;
    if (!/\.(rs|toml)$/.test(file) || !file.startsWith(this.app.cwd)) return;
    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => this.restart(), 300);
  }

  // ---- Panels ------------------------------------------------------------

  nextSession(): number {
    return ++this.session;
  }

  attach(session: number, panel: ComponentPanel): void {
    this.sessions.set(session, panel);
  }

  detach(session: number): void {
    this.sessions.delete(session);
  }

  settingsFor(component: string): PanelSettings {
    const device = vscode.workspace.getConfiguration('morpho').get<string>('preview.defaultDevice', 'pixel-8');
    const saved = this.context.workspaceState.get<Partial<PanelSettings>>(`morpho.panel.${component}`);
    return { ...DEFAULT_SETTINGS, device, ...saved };
  }

  saveSettings(component: string, settings: PanelSettings): void {
    void this.context.workspaceState.update(`morpho.panel.${component}`, settings);
  }

  scale(): number | undefined {
    const scale = vscode.workspace.getConfiguration('morpho').get<number>('preview.scale', 0);
    return scale > 0 ? scale : undefined;
  }

  reveal(file: string, line: number): void {
    const root = this.app?.dir ?? '';
    const absolute = path.isAbsolute(file) ? file : resolveSource(root, this.app?.cwd ?? root, file);
    void vscode.window.showTextDocument(vscode.Uri.file(absolute), {
      viewColumn: vscode.ViewColumn.One,
      selection: new vscode.Range(line - 1, 0, line - 1, 0),
    });
  }

  /** Shows a component's panel, docked in `column`. */
  openComponent(component: string, column: vscode.ViewColumn = vscode.ViewColumn.Beside): void {
    this.ensureServer();
    const existing = this.panels.get(component);
    if (existing) {
      existing.reveal();
      return;
    }
    const panel = new ComponentPanel(this, component, column, (p) => this.panels.delete(p.component));
    this.panels.set(component, panel);
    panel.update(this.serverProcess?.state);
  }

  /**
   * Every component (or those of the active file), each in its own docked
   * panel, spread over two editor groups beside the code.
   */
  async openAll(only?: string[]): Promise<void> {
    this.ensureServer();
    let components = only;
    if (!components) {
      const state = await this.ready();
      if (!state) return;
      components = [...new Set(state.previews.map((p) => p.component))];
    }
    components.forEach((component, i) => {
      const column = i % 2 === 0 ? vscode.ViewColumn.Two : vscode.ViewColumn.Three;
      this.openComponent(component, column);
    });
  }

  /** Waits for the build (with progress), for the list of previews. */
  private ready(): Promise<Extract<ServerState, { kind: 'ready' }> | undefined> {
    const server = this.serverProcess;
    if (!server) return Promise.resolve(undefined);
    if (server.state.kind === 'ready') return Promise.resolve(server.state);
    return Promise.resolve(
      vscode.window.withProgress(
        { location: vscode.ProgressLocation.Notification, title: 'Morpho: building the previews…' },
        () =>
          new Promise<Extract<ServerState, { kind: 'ready' }> | undefined>((resolve) => {
            const listener = (state: ServerState) => {
              if (state.kind === 'building') return;
              server.off('state', listener);
              if (state.kind === 'failed') {
                void vscode.window.showErrorMessage('Morpho: the previews did not build.', 'Show Output').then(
                  (choice) => choice && this.output.show(),
                );
                resolve(undefined);
              } else {
                resolve(state);
              }
            };
            server.on('state', listener);
          }),
      ),
    );
  }

  /** Ctrl+Alt+P: the active file's components, or a choice of all. */
  async openPreview(): Promise<void> {
    const doc = vscode.window.activeTextEditor?.document;
    const found = doc ? findPreviewFunctions(doc.getText()) : [];
    const components = [...new Set(found.map((f) => f.component))];
    if (components.length > 0) {
      await this.openAll(components);
      return;
    }
    this.ensureServer();
    const state = await this.ready();
    if (!state) return;
    const all = [...new Set(state.previews.map((p) => p.component))];
    if (all.length === 0) {
      void vscode.window.showInformationMessage('Morpho: no #[preview] in this app yet. Add one above a function that returns a view.');
      return;
    }
    const pick = await vscode.window.showQuickPick(all, { placeHolder: 'Component to preview' });
    if (pick) this.openComponent(pick);
  }

  // ---- CodeLens ------------------------------------------------------------

  provideCodeLenses(doc: vscode.TextDocument): vscode.CodeLens[] {
    return findPreviewFunctions(doc.getText()).flatMap((f) => {
      const range = new vscode.Range(f.line, 0, f.line, 0);
      return [
        new vscode.CodeLens(range, {
          title: `▶ Preview ${f.component}${f.count > 1 ? ` (${f.count})` : ''}`,
          command: 'morpho.openComponent',
          arguments: [f.component],
        }),
        new vscode.CodeLens(range, { title: '⧉ All components', command: 'morpho.openAll' }),
      ];
    });
  }

  // ---- Devices, running and templates --------------------------------------

  target(): RunTarget | undefined {
    return this.context.workspaceState.get<RunTarget>('morpho.target');
  }

  private showTarget(): void {
    const t = this.target();
    this.status.text = t ? `$(device-mobile) ${t.name}` : '$(device-mobile) Select device';
    this.status.tooltip = 'Morpho: the device to run the app on';
    this.status.show();
  }

  async selectDevice(): Promise<void> {
    const targets = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Window, title: 'Morpho: looking for devices' },
      () => listTargets(),
    );
    const items = [
      ...targets.map((t) => ({ label: t.name, description: t.platform === 'android' ? 'Android' : 'iOS simulator', target: t })),
      { label: 'Android: first connected device or emulator', description: 'Android', target: { platform: 'android', id: '', name: 'Android' } as RunTarget },
    ];
    if (process.platform === 'darwin') {
      items.push({ label: 'iOS: the booted or newest simulator', description: 'iOS', target: { platform: 'ios', id: '', name: 'iOS simulator' } });
    }
    const pick = await vscode.window.showQuickPick(items, { placeHolder: 'Run Morpho apps on' });
    if (!pick) return;
    await this.context.workspaceState.update('morpho.target', pick.target);
    this.showTarget();
  }

  async runOnDevice(watch: boolean): Promise<void> {
    const app = this.currentApp();
    if (!app) {
      void vscode.window.showWarningMessage('Morpho: open a file of the app to run.');
      return;
    }
    let target = this.target();
    if (!target) {
      await this.selectDevice();
      target = this.target();
      if (!target) return;
    }
    const args = [target.platform, 'run', '--app', app.name];
    if (target.id) args.push(target.platform === 'android' ? '--serial' : '--device', target.id);
    if (watch) args.push('--watch');
    this.terminal(app.cwd).sendText([...app.command, ...args].map(quote).join(' '));
  }

  private terminal(cwd: string): vscode.Terminal {
    const existing = vscode.window.terminals.find((t) => t.name === 'Morpho');
    existing?.dispose();
    const terminal = vscode.window.createTerminal({ name: 'Morpho', cwd });
    terminal.show();
    return terminal;
  }

  async newProject(): Promise<void> {
    const name = await vscode.window.showInputBox({
      prompt: 'Name of the new Morpho app (snake_case)',
      validateInput: (v) => (isSnakeCase(v) ? undefined : 'Lowercase letters, digits and _, starting with a letter'),
    });
    if (!name) return;
    const folders = await vscode.window.showOpenDialog({ canSelectFolders: true, canSelectFiles: false, openLabel: 'Create here' });
    if (!folders?.[0]) return;
    const target = path.join(folders[0].fsPath, name);
    this.terminal(folders[0].fsPath).sendText(['morpho', 'new', name, '--path', target].map(quote).join(' '));
    const choice = await vscode.window.showInformationMessage(`Morpho: creating ${name} in the terminal.`, 'Open Folder');
    if (choice) await vscode.commands.executeCommand('vscode.openFolder', vscode.Uri.file(target), { forceNewWindow: true });
  }

  /** Writes `src/<folder>/<name>.rs` and adds it to that folder's mod.rs. */
  async newFile(folder: 'pages' | 'components'): Promise<void> {
    const app = this.currentApp();
    if (!app) {
      void vscode.window.showWarningMessage('Morpho: open a file of the app first.');
      return;
    }
    const what = folder === 'pages' ? 'page' : 'component';
    const name = await vscode.window.showInputBox({
      prompt: `Name of the new ${what} (snake_case)`,
      validateInput: (v) => (isSnakeCase(v) ? undefined : 'Lowercase letters, digits and _, starting with a letter'),
    });
    if (!name) return;
    const dir = path.join(app.dir, 'src', folder);
    const file = path.join(dir, `${name}.rs`);
    if (fs.existsSync(file)) {
      void vscode.window.showErrorMessage(`Morpho: ${path.relative(app.dir, file)} already exists.`);
      return;
    }
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, folder === 'pages' ? pageFile(name) : componentFile(name));
    const modRs = path.join(dir, 'mod.rs');
    fs.writeFileSync(modRs, addModule(fs.existsSync(modRs) ? fs.readFileSync(modRs, 'utf8') : '', name));
    await vscode.window.showTextDocument(vscode.Uri.file(file));
    if (!fs.existsSync(path.join(app.dir, 'src', 'lib.rs')) || !fs.readFileSync(path.join(app.dir, 'src', 'lib.rs'), 'utf8').includes(`mod ${folder}`)) {
      void vscode.window.showInformationMessage(`Morpho: add \`mod ${folder};\` to src/lib.rs to build it.`);
    }
  }

  dispose(): void {
    this.serverProcess?.dispose();
    for (const panel of [...this.panels.values()]) panel.dispose();
    this.status.dispose();
    this.output.dispose();
  }
}

/** Quotes a shell word when it needs it. */
function quote(word: string): string {
  return /^[\w./:@=-]+$/.test(word) ? word : `"${word.replace(/(["\\$`])/g, '\\$1')}"`;
}

/** The app whose folder holds `start`: the nearest Cargo.toml with a package. */
function findApp(start: string): AppInfo | undefined {
  let dir = start;
  for (;;) {
    const manifest = path.join(dir, 'Cargo.toml');
    if (fs.existsSync(manifest)) {
      const name = packageName(fs.readFileSync(manifest, 'utf8'));
      if (name && !name.startsWith('morpho-') && name !== 'xtask') return describe(name, dir);
    }
    const parent = path.dirname(dir);
    if (parent === dir) return undefined;
    dir = parent;
  }
}

function firstWorkspaceApp(): AppInfo | undefined {
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    const app = findApp(folder.uri.fsPath);
    if (app) return app;
    // The Morpho repository: its gallery.
    const gallery = path.join(folder.uri.fsPath, 'examples', 'gallery');
    if (fs.existsSync(path.join(gallery, 'Cargo.toml'))) return describe('gallery', gallery);
  }
  return undefined;
}

/** How to run Morpho's CLI for the app in `dir`. */
function describe(name: string, dir: string): AppInfo {
  const setting = vscode.workspace.getConfiguration('morpho').get<string>('command', 'auto').trim();
  if (setting && setting !== 'auto') {
    return { name, dir, command: setting.split(/\s+/), cwd: dir };
  }
  // Inside the Morpho repository, the CLI is its xtask.
  let up = dir;
  for (;;) {
    if (fs.existsSync(path.join(up, 'xtask', 'Cargo.toml')) && fs.existsSync(path.join(up, 'crates', 'morpho-cli'))) {
      return { name, dir, command: ['cargo', 'xtask'], cwd: up };
    }
    const parent = path.dirname(up);
    if (parent === up) break;
    up = parent;
  }
  return { name, dir, command: ['morpho'], cwd: dir };
}

/** A preview's file!() path: relative to the workspace cargo ran in. */
function resolveSource(appDir: string, cwd: string, file: string): string {
  for (const base of [cwd, appDir]) {
    const candidate = path.join(base, file);
    if (fs.existsSync(candidate)) return candidate;
  }
  return path.join(cwd, file);
}

export function activate(context: vscode.ExtensionContext): void {
  const controller = new Controller(context);
  const command = (id: string, run: (...args: any[]) => unknown) =>
    context.subscriptions.push(vscode.commands.registerCommand(id, run));

  context.subscriptions.push(
    controller,
    vscode.window.registerTreeDataProvider('morpho.previews', controller.tree),
    vscode.languages.registerCodeLensProvider({ language: 'rust' }, controller),
    vscode.workspace.onDidSaveTextDocument((doc) => controller.saved(doc)),
  );
  command('morpho.openPreview', () => controller.openPreview());
  command('morpho.openComponent', (component?: string) => {
    if (component) controller.openComponent(component);
    else void controller.openPreview();
  });
  command('morpho.openAll', () => controller.openAll());
  command('morpho.refresh', () => controller.refresh());
  command('morpho.restartServer', () => controller.refresh());
  command('morpho.revealSource', (file: string, line: number) => controller.reveal(file, line));
  command('morpho.newProject', () => controller.newProject());
  command('morpho.newPage', () => controller.newFile('pages'));
  command('morpho.newComponent', () => controller.newFile('components'));
  command('morpho.selectDevice', () => controller.selectDevice());
  command('morpho.refreshDevices', () => controller.selectDevice());
  command('morpho.runOnDevice', () => controller.runOnDevice(false));
  command('morpho.watchOnDevice', () => controller.runOnDevice(true));
}

export function deactivate(): void {}
