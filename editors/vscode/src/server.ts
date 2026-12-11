// The preview server process: started with `morpho preview --serve`, it
// builds the app, prints its port and token, and talks JSON lines over
// TCP on 127.0.0.1 (docs/preview.md §2).

import { ChildProcess, spawn } from 'node:child_process';
import { EventEmitter } from 'node:events';
import * as net from 'node:net';

import { buildErrors, DeviceInfo, parsePortLine, PreviewInfo } from './model';

export type ServerState =
  | { kind: 'building' }
  | { kind: 'ready'; previews: PreviewInfo[]; devices: DeviceInfo[] }
  | { kind: 'failed'; errors: string };

export interface Frame {
  session: number;
  width: number;
  height: number;
  logical: [number, number];
  data: string;
}

/** A line from the server (docs/preview.md §2). */
type ServerMessage =
  | { type: 'list'; previews: PreviewInfo[]; devices: DeviceInfo[] }
  | ({ type: 'frame' } & Frame)
  | { type: 'panic'; session: number; message: string }
  | { type: 'error'; message: string };

/**
 * One run of the server. Events: `state` (ServerState), `frame` (Frame),
 * `panic` ({session, message}), `log` (string).
 */
export class PreviewServer extends EventEmitter {
  private process?: ChildProcess;
  private socket?: net.Socket;
  private buffer = '';
  private output = '';
  private disposed = false;
  state: ServerState = { kind: 'building' };

  constructor(
    private readonly command: string,
    private readonly args: string[],
    private readonly cwd: string,
  ) {
    super();
  }

  start(): void {
    this.setState({ kind: 'building' });
    const child = spawn(this.command, this.args, {
      cwd: this.cwd,
      shell: process.platform === 'win32',
      // Its own process group: stopping it stops cargo and the app too.
      detached: process.platform !== 'win32',
      env: { ...process.env, CARGO_TERM_COLOR: 'never' },
    });
    this.process = child;
    let stdout = '';
    child.stdout?.on('data', (chunk: Buffer) => {
      stdout += chunk.toString();
      let newline: number;
      while ((newline = stdout.indexOf('\n')) >= 0) {
        const line = stdout.slice(0, newline);
        stdout = stdout.slice(newline + 1);
        const port = parsePortLine(line);
        if (port && !this.socket) {
          this.connect(port.port, port.token);
        } else {
          this.log(line);
        }
      }
    });
    child.stderr?.on('data', (chunk: Buffer) => {
      const text = chunk.toString();
      this.output += text;
      if (this.output.length > 200_000) this.output = this.output.slice(-100_000);
      this.log(text.replace(/\n$/, ''));
    });
    child.on('error', (e) => this.fail(`Could not run \`${this.command}\`: ${e.message}`));
    child.on('exit', (code) => {
      if (this.disposed) return;
      if (this.state.kind !== 'ready') {
        this.fail(buildErrors(this.output) || `The preview server stopped (exit code ${code}).`);
      } else {
        this.fail(`The preview server stopped (exit code ${code}).\n${buildErrors(this.output, 20)}`);
      }
    });
  }

  private connect(port: number, token: string): void {
    const socket = net.createConnection({ host: '127.0.0.1', port }, () => {
      socket.setNoDelay(true);
      this.send({ cmd: 'hello', token });
      this.send({ cmd: 'list' });
    });
    this.socket = socket;
    socket.setEncoding('utf8');
    socket.on('data', (chunk: string) => {
      this.buffer += chunk;
      let newline: number;
      while ((newline = this.buffer.indexOf('\n')) >= 0) {
        const line = this.buffer.slice(0, newline);
        this.buffer = this.buffer.slice(newline + 1);
        if (line) this.receive(line);
      }
    });
    socket.on('error', (e) => this.fail(`Lost the preview server: ${e.message}`));
  }

  private receive(line: string): void {
    let message: ServerMessage;
    try {
      message = JSON.parse(line) as ServerMessage;
    } catch {
      return;
    }
    switch (message.type) {
      case 'list':
        this.setState({ kind: 'ready', previews: message.previews, devices: message.devices });
        break;
      case 'frame':
        this.emit('frame', message);
        break;
      case 'panic':
        this.emit('panic', { session: message.session, message: message.message });
        break;
      case 'error':
        this.log(`preview server: ${message.message}`);
        break;
    }
  }

  send(message: Record<string, unknown>): void {
    this.socket?.write(JSON.stringify(message) + '\n');
  }

  private setState(state: ServerState): void {
    this.state = state;
    this.emit('state', state);
  }

  private fail(errors: string): void {
    if (this.state.kind === 'failed') return;
    this.setState({ kind: 'failed', errors });
  }

  private log(text: string): void {
    if (text) this.emit('log', text);
  }

  dispose(): void {
    this.disposed = true;
    this.socket?.destroy();
    if (this.process) stopTree(this.process);
    this.removeAllListeners();
  }
}

/**
 * Stops a process started with `detached` on Unix (its whole group: cargo,
 * morpho and the app) or its tree on Windows.
 */
export function stopTree(child: ChildProcess): void {
  const pid = child.pid;
  if (pid === undefined || child.exitCode !== null) return;
  try {
    if (process.platform === 'win32') {
      spawn('taskkill', ['/pid', String(pid), '/T', '/F']);
    } else {
      process.kill(-pid, 'SIGTERM');
    }
  } catch {
    child.kill();
  }
}
