// What the extension knows about previews, and the pure logic around them:
// grouping by component, the variants a panel shows, the messages it
// sends. No `vscode` import here, so it runs under `node --test`.

export type LookName = 'material' | 'cupertino';

/** A `#[preview]`, as the server lists it. */
export interface PreviewInfo {
  id: number;
  component: string;
  name: string;
  function: string;
  module: string;
  file: string;
  line: number;
  device: string | null;
  size: [number, number] | null;
  dark: boolean | null;
  look: LookName | null;
  font_scale: number | null;
}

export interface DeviceInfo {
  id: string;
  name: string;
  width: number;
  height: number;
  look: LookName;
}

/** A component panel's toolbar. */
export interface PanelSettings {
  device: string;
  theme: 'light' | 'dark' | 'both';
  look: 'auto' | LookName | 'both';
  fontScale: number;
}

export const DEFAULT_SETTINGS: PanelSettings = {
  device: 'pixel-8',
  theme: 'light',
  look: 'auto',
  fontScale: 1,
};

/** One frame in a panel: a preview, in one theme and look. */
export interface Variant {
  /** Stable across rebuilds: the panel keeps its place by it. */
  key: string;
  preview: PreviewInfo;
  dark?: boolean;
  look?: LookName;
  label: string;
}

/** Previews grouped by component, each group in source order. */
export function groupByComponent(previews: PreviewInfo[]): Map<string, PreviewInfo[]> {
  const sorted = [...previews].sort(
    (a, b) => a.file.localeCompare(b.file) || a.line - b.line || a.name.localeCompare(b.name),
  );
  const groups = new Map<string, PreviewInfo[]>();
  for (const p of sorted) {
    const group = groups.get(p.component) ?? [];
    group.push(p);
    groups.set(p.component, group);
  }
  return groups;
}

/**
 * The frames a component panel shows: each preview, times light and dark
 * when the toolbar asks for both, times Material and Cupertino likewise.
 * What a preview fixes itself is not multiplied.
 */
export function variants(previews: PreviewInfo[], s: PanelSettings): Variant[] {
  const out: Variant[] = [];
  for (const p of previews) {
    const darks: (boolean | undefined)[] =
      p.dark !== null ? [undefined] : s.theme === 'both' ? [false, true] : [s.theme === 'dark'];
    const looks: (LookName | undefined)[] =
      p.look !== null
        ? [undefined]
        : s.look === 'both'
          ? ['material', 'cupertino']
          : s.look === 'auto'
            ? [undefined]
            : [s.look];
    for (const look of looks) {
      for (const dark of darks) {
        const parts = [p.name];
        if (s.theme === 'both' && dark !== undefined) parts.push(dark ? 'Dark' : 'Light');
        if (s.look === 'both' && look !== undefined) parts.push(look === 'material' ? 'Material' : 'Cupertino');
        out.push({
          key: `${p.component}/${p.name}/${dark ?? '-'}/${look ?? '-'}`,
          preview: p,
          dark,
          look,
          label: parts.join(' · '),
        });
      }
    }
  }
  return out;
}

/** The `open` (or `set`) fields for a variant under the toolbar. */
export function sessionSettings(v: Variant, s: PanelSettings, scale: number): Record<string, unknown> {
  const fields: Record<string, unknown> = {
    device: s.device,
    dark: v.dark ?? s.theme === 'dark',
    font_scale: s.fontScale,
    scale,
  };
  const look = v.look ?? (s.look === 'material' || s.look === 'cupertino' ? s.look : undefined);
  if (look) fields.look = look;
  return fields;
}

/** `MORPHO_PREVIEW_PORT <port> <token>`, the server's first line. */
export function parsePortLine(line: string): { port: number; token: string } | undefined {
  const m = /^MORPHO_PREVIEW_PORT (\d+) ([0-9a-f]+)\s*$/.exec(line);
  return m ? { port: Number(m[1]), token: m[2] } : undefined;
}

/** The component a preview function shows, as `#[preview]` names it. */
export function componentOf(fn: string): string {
  if (fn.endsWith('_preview') && fn.length > '_preview'.length) return fn.slice(0, -'_preview'.length);
  if (fn.startsWith('preview_') && fn.length > 'preview_'.length) return fn.slice('preview_'.length);
  return fn;
}

/** A `#[preview]` function in a source file, for CodeLens. */
export interface PreviewFn {
  name: string;
  /** Its first `#[preview]` line, 0-based. */
  line: number;
  component: string;
  count: number;
}

/** Finds `#[preview]` functions with a text scan (the server is the truth). */
export function findPreviewFunctions(text: string): PreviewFn[] {
  const lines = text.split(/\r?\n/);
  const found: PreviewFn[] = [];
  let first = -1;
  let count = 0;
  let component: string | undefined;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    const attr = /^#\[(?:[\w:]*::)?preview\b(.*)\]$/.exec(line);
    if (attr) {
      if (first < 0) first = i;
      count++;
      const named = /component\s*=\s*"([^"]+)"/.exec(attr[1]);
      if (named) component = named[1];
      continue;
    }
    if (first < 0) continue;
    if (line.startsWith('#[') || line.startsWith('///') || line === '') continue;
    const fn = /^(?:pub(?:\([^)]*\))?\s+)?fn\s+(\w+)/.exec(line);
    if (fn) found.push({ name: fn[1], line: first, component: component ?? componentOf(fn[1]), count });
    first = -1;
    count = 0;
    component = undefined;
  }
  return found;
}

/** The `[package]` name in a Cargo.toml. */
export function packageName(cargoToml: string): string | undefined {
  let inPackage = false;
  for (const raw of cargoToml.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith('[')) {
      inPackage = line === '[package]';
      continue;
    }
    const m = inPackage ? /^name\s*=\s*"([^"]+)"/.exec(line) : null;
    if (m) return m[1];
  }
  return undefined;
}

/** The last compiler errors in a build's output, for the panel. */
export function buildErrors(output: string, max = 40): string {
  const lines = output.split(/\r?\n/);
  const start = lines.findIndex((l) => /^error(\[|:)/.test(l));
  const relevant = start >= 0 ? lines.slice(start) : lines.slice(-max);
  return relevant.slice(0, max).join('\n').trim();
}
