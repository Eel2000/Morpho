// Morpho for VS Code: live previews docked by component, CodeLens on
// #[preview] functions, templates, and running the app on a device
// (docs/preview.md).

import { ChildProcess, spawn } from 'node:child_process';
import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vscode from 'vscode';

import {
  Action,
  ACTIONS,
  cliArgs,
  DebugInfo,
  debugServerArgs,
  lldbAttachConfig,
  parseDebugLine,
  quote,
} from './actions';
import { listTargets, RunTarget } from './devices';
import { DEFAULT_SETTINGS, findPreviewFunctions, packageName, PanelSettings } from './model';
import { ComponentPanel, PreviewHost } from './panel';
import { Frame, PreviewServer, ServerState, stopTree } from './server';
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
  /** `run --debug-server` processes, by the debug session they serve. */
  private readonly debugServers = new Map<string, ChildProcess>();
  private readonly buttons = (
    [
      ['$(play)', 'morpho.start', 'Morpho: Start on the device'],
      ['$(debug-alt)', 'morpho.debug', 'Morpho: Debug on the device'],
      ['$(eye)', 'morpho.watch', 'Morpho: Start and watch (restart on save)'],
      ['$(debug-stop)', 'morpho.stop', 'Morpho: Stop'],
    ] as const
  ).map(([text, command, tooltip], i) => {
    const item = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 49 - i);
    item.text = text;
    item.command = command;
    item.tooltip = tooltip;
    return item;
  });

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
    server.on('frame', (frame: Frame) => this.sessions.get(frame.session)?.frame(frame));
    server.on('panic', ({ session, message }: { session: number; message: string }) =>
      this.sessions.get(session)?.panic(session, message),
    );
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
    for (const button of this.buttons) button.show();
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

  /** Start, debug, watch, build, release…: a VS Code task, so errors reach Problems. */
  async runAction(action: Action): Promise<void> {
    const app = this.currentApp();
    if (!app) {
      void vscode.window.showWarningMessage('Morpho: open a file of the app first.');
      return;
    }
    let target: RunTarget | undefined;
    if (ACTIONS[action].onDevice) {
      target = this.target();
      if (!target) {
        await this.selectDevice();
        target = this.target();
        if (!target) return;
      }
    }
    await vscode.tasks.executeTask(makeTask(app, action, target));
  }

  /** Stops the app's running tasks (start, watch, debug, desktop). */
  stop(): void {
    const running = vscode.tasks.taskExecutions.filter((e) => e.task.definition.type === 'morpho');
    for (const execution of running) execution.terminate();
    if (running.length === 0) void vscode.window.setStatusBarMessage('Morpho: nothing is running', 2000);
  }

  /**
   * Debugs the app on the chosen phone or simulator with VS Code's
   * debugger: breakpoints in the editor (docs/debugging.md).
   */
  async debugOnDevice(): Promise<void> {
    let target = this.target();
    if (!target) {
      await this.selectDevice();
      target = this.target();
      if (!target) return;
    }
    const config = await this.prepareDeviceDebug(target);
    if (!config) return;
    const app = this.currentApp();
    const folder = app && vscode.workspace.getWorkspaceFolder(vscode.Uri.file(app.dir));
    await vscode.debug.startDebugging(folder, config);
  }

  /**
   * Builds, installs and starts the app waiting for a debugger
   * (`run --debug-server`), and gives CodeLLDB's configuration to attach.
   * The process keeps lldb-server running until the session ends.
   */
  async prepareDeviceDebug(target: RunTarget): Promise<vscode.DebugConfiguration | undefined> {
    const app = this.currentApp();
    if (!app) {
      void vscode.window.showWarningMessage('Morpho: open a file of the app to debug.');
      return undefined;
    }
    if (!(await ensureCodeLldb())) {
      // CodeLLDB could not be installed (offline, or disabled): LLDB in the terminal.
      await vscode.tasks.executeTask(makeTask(app, 'debug', target));
      return undefined;
    }
    const [command, ...prefix] = app.command;
    const args = [...prefix, ...debugServerArgs(app.name, target)];
    this.output.show(true);
    this.output.appendLine(`> ${[command, ...args].map(quote).join(' ')}`);
    const child = spawn(command, args, {
      cwd: app.cwd,
      shell: process.platform === 'win32',
      detached: process.platform !== 'win32',
      env: { ...process.env, CARGO_TERM_COLOR: 'never' },
    });
    const info = await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: `Morpho: building and starting ${app.name} on ${target.name} for the debugger…`,
        cancellable: true,
      },
      (_progress, token) =>
        new Promise<DebugInfo | undefined>((resolve) => {
          let pending = '';
          child.stdout?.on('data', (chunk: Buffer) => {
            pending += chunk.toString();
            let newline: number;
            while ((newline = pending.indexOf('\n')) >= 0) {
              const line = pending.slice(0, newline);
              pending = pending.slice(newline + 1);
              const parsed = parseDebugLine(line);
              if (parsed) resolve(parsed);
              else this.output.appendLine(line);
            }
          });
          child.stderr?.on('data', (chunk: Buffer) => this.output.append(chunk.toString()));
          child.on('error', (e) => {
            this.output.appendLine(`Could not run ${command}: ${e.message}`);
            resolve(undefined);
          });
          child.on('exit', () => resolve(undefined));
          token.onCancellationRequested(() => resolve(undefined));
        }),
    );
    if (!info) {
      stopTree(child);
      void vscode.window
        .showErrorMessage('Morpho: the app did not start for the debugger.', 'Show Output')
        .then((c) => c && this.output.show());
      return undefined;
    }
    const session = `morpho-${Date.now()}-${info.pid}`;
    this.debugServers.set(session, child);
    this.output.appendLine(`Attaching VS Code's debugger to pid ${info.pid}.`);
    return lldbAttachConfig(info, `Morpho: ${app.name} on ${target.name}`, session) as vscode.DebugConfiguration;
  }

  /** A device session ended: its `--debug-server` cleans up and exits. */
  debugEnded(session: vscode.DebugSession): void {
    const id: unknown = session.configuration.morphoSession;
    if (typeof id !== 'string') return;
    const child = this.debugServers.get(id);
    if (!child) return;
    this.debugServers.delete(id);
    child.stdin?.end();
    setTimeout(() => stopTree(child), 10_000);
  }

  /**
   * Debugs the app in its desktop window with VS Code's debugger
   * (CodeLLDB): breakpoints in the editor. Android and iOS debug in the
   * terminal (`run --debug`, the NDK's LLDB or rust-lldb).
   */
  async debugDesktop(): Promise<void> {
    const app = this.currentApp();
    if (!app) return;
    if (!(await ensureCodeLldb())) return;
    const folder = vscode.workspace.getWorkspaceFolder(vscode.Uri.file(app.dir));
    await vscode.debug.startDebugging(folder, desktopDebugConfig(app));
  }

  /** Tasks for the current app, for Terminal > Run Task. */
  provideTasks(): vscode.Task[] {
    const app = this.currentApp();
    if (!app) return [];
    const target = this.target();
    return (Object.keys(ACTIONS) as Action[])
      .filter((a) => !ACTIONS[a].onDevice || target)
      .map((a) => makeTask(app, a, target));
  }

  /** A `"type": "morpho"` task from tasks.json. */
  resolveTask(task: vscode.Task): vscode.Task | undefined {
    const d = task.definition as MorphoTaskDefinition;
    if (!(d.action in ACTIONS)) return undefined;
    const app = (d.app && this.app?.name === d.app ? this.app : undefined) ?? this.currentApp();
    if (!app) return undefined;
    const target: RunTarget | undefined = d.platform
      ? { platform: d.platform, id: d.device ?? '', name: d.device ?? d.platform }
      : this.target();
    const resolved = makeTask(d.app ? { ...app, name: d.app } : app, d.action, target);
    resolved.definition = d;
    return resolved;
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
    for (const button of this.buttons) button.dispose();
    for (const child of this.debugServers.values()) stopTree(child);
    this.output.dispose();
  }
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

const CODELLDB = 'vadimcn.vscode-lldb';

/**
 * CodeLLDB, which Morpho's debugging runs on. VS Code installs it with
 * Morpho (`extensionDependencies`); if it is missing anyway (uninstalled
 * since, or a .vsix installed offline), it is installed here, without
 * asking. False if that failed: no network, or the extension is disabled.
 */
async function ensureCodeLldb(): Promise<boolean> {
  if (vscode.extensions.getExtension(CODELLDB)) return true;
  try {
    await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: 'Morpho: installing CodeLLDB for debugging…' },
      () => Promise.resolve(vscode.commands.executeCommand('workbench.extensions.installExtension', CODELLDB)),
    );
  } catch (e) {
    void vscode.window.showWarningMessage(
      `Morpho: CodeLLDB could not be installed (${e instanceof Error ? e.message : String(e)}). Debugging falls back to LLDB in the terminal.`,
    );
    return false;
  }
  // A just-installed extension is usable once VS Code has registered it.
  for (let i = 0; i < 50 && !vscode.extensions.getExtension(CODELLDB); i++) {
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  if (vscode.extensions.getExtension(CODELLDB)) return true;
  void vscode.window.showWarningMessage(
    'Morpho: CodeLLDB is installed but not active (disabled?). Enable it, or debug in the terminal.',
  );
  return false;
}

interface MorphoTaskDefinition extends vscode.TaskDefinition {
  action: Action;
  app?: string;
  platform?: 'android' | 'ios';
  device?: string;
}

/** A task running Morpho's CLI for `action`. */
function makeTask(app: AppInfo, action: Action, target?: RunTarget): vscode.Task {
  const info = ACTIONS[action];
  const definition: MorphoTaskDefinition = { type: 'morpho', action, app: app.name };
  if (info.onDevice && target) {
    definition.platform = target.platform;
    if (target.id) definition.device = target.id;
  }
  const [command, ...prefix] = app.command;
  const execution = new vscode.ShellExecution(
    command,
    [...prefix, ...cliArgs(action, app.name, info.onDevice ? target : undefined)].map((w) => ({
      value: w,
      quoting: vscode.ShellQuoting.Strong,
    })),
    { cwd: app.cwd },
  );
  const where = info.onDevice && target ? ` on ${target.name}` : '';
  const task = new vscode.Task(
    definition,
    vscode.TaskScope.Workspace,
    `${info.title} ${app.name}${where}`,
    'morpho',
    execution,
    ['$morpho-rustc'],
  );
  task.isBackground = info.longRunning;
  task.presentationOptions = {
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Dedicated,
    clear: true,
    focus: action === 'debug',
  };
  if (action === 'build' || action === 'release') task.group = vscode.TaskGroup.Build;
  return task;
}

/** CodeLLDB's launch configuration for the app's desktop window. */
function desktopDebugConfig(app: AppInfo): vscode.DebugConfiguration {
  return {
    type: 'lldb',
    request: 'launch',
    name: `Morpho: ${app.name} (desktop)`,
    cargo: { args: ['build', '-p', app.name], filter: { kind: 'bin' } },
    cwd: app.cwd,
  };
}

/** A preview's file!() path: relative to the workspace cargo ran in. */
function resolveSource(appDir: string, cwd: string, file: string): string {
  for (const base of [cwd, appDir]) {
    const candidate = path.join(base, file);
    if (fs.existsSync(candidate)) return candidate;
  }
  return path.join(cwd, file);
}

/**
 * `"type": "morpho"` in launch.json (F5): the desktop window under
 * CodeLLDB, or `run --debug` in a terminal for Android and iOS.
 */
class DebugProvider implements vscode.DebugConfigurationProvider {
  constructor(private readonly controller: Controller) {}

  provideDebugConfigurations(): vscode.DebugConfiguration[] {
    return [
      { type: 'morpho', request: 'launch', name: 'Morpho: desktop window', target: 'desktop' },
      { type: 'morpho', request: 'launch', name: 'Morpho: Android', target: 'android' },
      { type: 'morpho', request: 'launch', name: 'Morpho: iOS simulator', target: 'ios' },
    ];
  }

  async resolveDebugConfiguration(
    _folder: vscode.WorkspaceFolder | undefined,
    config: vscode.DebugConfiguration,
  ): Promise<vscode.DebugConfiguration | undefined> {
    const target = (config.target ?? 'desktop') as 'desktop' | RunTarget['platform'];
    const app = this.controller.currentApp();
    if (!app) {
      void vscode.window.showWarningMessage('Morpho: open a file of the app to debug.');
      return undefined;
    }
    if (target === 'desktop') {
      if (!(await ensureCodeLldb())) return undefined;
      return desktopDebugConfig(app);
    }
    // The phones: the app waits for the debugger, then CodeLLDB attaches.
    const chosen = this.controller.target();
    const device: RunTarget =
      chosen && chosen.platform === target ? chosen : { platform: target, id: '', name: target === 'ios' ? 'iOS simulator' : 'Android' };
    return this.controller.prepareDeviceDebug(device);
  }
}

export function activate(context: vscode.ExtensionContext): void {
  const controller = new Controller(context);
  const command = <A extends unknown[]>(id: string, run: (...args: A) => unknown) =>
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
  command('morpho.runOnDevice', () => controller.runAction('start'));
  command('morpho.watchOnDevice', () => controller.runAction('watch'));
  command('morpho.start', () => controller.runAction('start'));
  command('morpho.debug', () => controller.debugOnDevice());
  command('morpho.debugInTerminal', () => controller.runAction('debug'));
  command('morpho.watch', () => controller.runAction('watch'));
  command('morpho.build', () => controller.runAction('build'));
  command('morpho.release', () => controller.runAction('release'));
  command('morpho.startDesktop', () => controller.runAction('desktop'));
  command('morpho.watchDesktop', () => controller.runAction('desktopWatch'));
  command('morpho.debugDesktop', () => controller.debugDesktop());
  command('morpho.doctor', () => controller.runAction('doctor'));
  command('morpho.stop', () => controller.stop());
  context.subscriptions.push(
    vscode.tasks.registerTaskProvider('morpho', {
      provideTasks: () => controller.provideTasks(),
      resolveTask: (task) => controller.resolveTask(task),
    }),
    vscode.debug.registerDebugConfigurationProvider('morpho', new DebugProvider(controller)),
    vscode.debug.onDidTerminateDebugSession((session) => controller.debugEnded(session)),
  );
}

export function deactivate(): void {}
