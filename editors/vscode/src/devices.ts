// Phones and emulators to run the app on: `adb devices` and, on a Mac, the
// iOS simulators.

import { execFile } from 'node:child_process';

export interface RunTarget {
  platform: 'android' | 'ios';
  id: string;
  name: string;
}

function run(command: string, args: string[]): Promise<string> {
  return new Promise((resolve) => {
    execFile(command, args, { timeout: 15_000 }, (error, stdout) => resolve(error ? '' : stdout));
  });
}

/** `adb devices -l` lines: serial, state, then key:value pairs. */
export function parseAdb(output: string): RunTarget[] {
  return output
    .split(/\r?\n/)
    .slice(1)
    .map((line) => line.trim().split(/\s+/))
    .filter((words) => words.length >= 2 && words[1] === 'device')
    .map((words) => {
      const model = words.find((w) => w.startsWith('model:'))?.slice('model:'.length).replace(/_/g, ' ');
      return { platform: 'android' as const, id: words[0], name: model ? `${model} (${words[0]})` : words[0] };
    });
}

/** `xcrun simctl list devices available -j`: booted ones first. */
export function parseSimctl(output: string): RunTarget[] {
  try {
    const json = JSON.parse(output) as { devices: Record<string, { name: string; udid: string; state: string }[]> };
    return Object.values(json.devices)
      .flat()
      .sort((a, b) => Number(b.state === 'Booted') - Number(a.state === 'Booted'))
      .map((d) => ({
        platform: 'ios' as const,
        id: d.udid,
        name: `${d.name}${d.state === 'Booted' ? ' (booted)' : ''}`,
      }));
  } catch {
    return [];
  }
}

export async function listTargets(): Promise<RunTarget[]> {
  const android = parseAdb(await run('adb', ['devices', '-l']));
  const ios = process.platform === 'darwin' ? parseSimctl(await run('xcrun', ['simctl', 'list', 'devices', 'available', '-j'])) : [];
  return [...android, ...ios];
}
