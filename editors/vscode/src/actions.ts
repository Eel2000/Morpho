// The app's lifecycle as Morpho's command line runs it: start, debug,
// watch, build, release, the desktop window, doctor. One table, used by
// the commands, the status bar and VS Code tasks. No `vscode` import.

import { RunTarget } from './devices';

export type Action =
  | 'start'
  | 'debug'
  | 'watch'
  | 'build'
  | 'release'
  | 'desktop'
  | 'desktopWatch'
  | 'doctor';

export interface ActionInfo {
  title: string;
  /** Needs a platform: Android or iOS. */
  onDevice: boolean;
  /** Keeps running (logs, watch) until stopped. */
  longRunning: boolean;
}

export const ACTIONS: Record<Action, ActionInfo> = {
  start: { title: 'Start', onDevice: true, longRunning: true },
  debug: { title: 'Debug', onDevice: true, longRunning: true },
  watch: { title: 'Start and Watch', onDevice: true, longRunning: true },
  build: { title: 'Build', onDevice: true, longRunning: false },
  release: { title: 'Release Build', onDevice: true, longRunning: false },
  desktop: { title: 'Start in a Desktop Window', onDevice: false, longRunning: true },
  desktopWatch: { title: 'Start in a Desktop Window and Watch', onDevice: false, longRunning: true },
  doctor: { title: 'Doctor', onDevice: false, longRunning: false },
};

/**
 * The arguments after `morpho` (or `cargo xtask`) for `action` on `app`.
 * `target` is where it runs: its platform, and its device when one was
 * chosen (an empty id lets the CLI pick).
 */
export function cliArgs(action: Action, app: string, target?: RunTarget): string[] {
  switch (action) {
    case 'doctor':
      return ['doctor'];
    case 'desktop':
      return ['preview', '--app', app];
    case 'desktopWatch':
      return ['preview', '--app', app, '--watch'];
    default:
      break;
  }
  const platform = target?.platform ?? 'android';
  const device =
    target?.id ? [platform === 'android' ? '--serial' : '--device', target.id] : [];
  switch (action) {
    case 'start':
      return [platform, 'run', '--app', app, ...device];
    case 'debug':
      return [platform, 'run', '--app', app, ...device, '--debug'];
    case 'watch':
      return [platform, 'run', '--app', app, ...device, '--watch'];
    case 'build':
      return [platform, 'build', '--app', app];
    case 'release':
      // Android: an unsigned bundle (.aab) with Gradle, which prints where.
      // iOS: an optimised simulator build; device archives come later.
      return platform === 'android' ? ['android', 'release', '--app', app] : ['ios', 'build', '--app', app, '--release'];
  }
}

/** A shell word, quoted when it needs it. */
export function quote(word: string): string {
  return /^[\w./:@=-]+$/.test(word) ? word : `"${word.replace(/(["\\$`])/g, '\\$1')}"`;
}

/** What `run --debug-server` prints: how to attach to the waiting app. */
export interface DebugInfo {
  platform: 'android' | 'ios-simulator';
  pid: number;
  /** LLDB commands that reach the device (Android: its platform server). */
  initCommands: string[];
  serial?: string;
  package?: string;
  app?: string;
}

/** `MORPHO_DEBUG {json}`, the CLI's line once the app waits. */
export function parseDebugLine(line: string): DebugInfo | undefined {
  const prefix = 'MORPHO_DEBUG ';
  if (!line.startsWith(prefix)) return undefined;
  try {
    const info = JSON.parse(line.slice(prefix.length)) as Partial<DebugInfo>;
    if (typeof info.pid !== 'number' || info.pid <= 0 || !Array.isArray(info.initCommands)) return undefined;
    return info as DebugInfo;
  } catch {
    return undefined;
  }
}

/** The CLI arguments that build, install and start the app waiting for VS Code's debugger. */
export function debugServerArgs(app: string, target: RunTarget): string[] {
  return [...cliArgs('start', app, target), '--debug-server'];
}

/**
 * CodeLLDB's attach configuration: connect (Android: to lldb-server
 * through adb), then attach to the waiting pid. Rust's formatters come
 * with `sourceLanguages`.
 */
export function lldbAttachConfig(info: DebugInfo, name: string, session: string): Record<string, unknown> {
  return {
    type: 'lldb',
    request: 'attach',
    name,
    pid: info.pid,
    initCommands: info.initCommands,
    sourceLanguages: ['rust'],
    morphoSession: session,
  };
}
