// What "Morpho: New Page…" and "New Component…" write: the file, with a
// preview, and the line that adds it to its folder's mod.rs. Follows the
// layout `morpho new` makes (docs/project-structure.md).

/** A Rust name for a module and its function: snake_case. */
export function isSnakeCase(name: string): boolean {
  return /^[a-z][a-z0-9_]*$/.test(name) && !RESERVED.has(name);
}

const RESERVED = new Set([
  'as', 'async', 'await', 'break', 'const', 'continue', 'crate', 'dyn', 'else', 'enum', 'extern',
  'false', 'fn', 'for', 'if', 'impl', 'in', 'let', 'loop', 'match', 'mod', 'move', 'mut', 'pub',
  'ref', 'return', 'self', 'static', 'struct', 'super', 'trait', 'true', 'type', 'unsafe', 'use',
  'where', 'while', 'mod', 'preview',
]);

/** `todo_row` → `Todo row`. */
export function title(name: string): string {
  const words = name.split('_').filter(Boolean).join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function componentFile(name: string): string {
  return `use morpho_ui::prelude::*;

/// ${title(name)}.
#[component]
pub fn ${name}(label: String) -> impl View {
    text(label).font_size(17.0).padding(16.0)
}

#[preview(width = 360, height = 120)]
#[preview(name = "Dark", width = 360, height = 120, dark)]
fn ${name}_preview() -> impl View {
    ${name}("${title(name)}".into())
}
`;
}

export function pageFile(name: string): string {
  return `use morpho_ui::prelude::*;

/// The ${title(name).toLowerCase()} screen.
#[component]
pub fn ${name}() -> impl View {
    scroll(
        vstack((
            text("${title(name)}").font_size(28.0).bold(),
            text("A new screen."),
        ))
        .spacing(8.0)
        .padding(16.0),
    )
    .navigation_title("${title(name)}")
}

#[preview]
#[preview(name = "Dark", dark)]
#[preview(name = "iPhone", device = "iphone-15")]
fn ${name}_preview() -> impl View {
    navigation_stack(${name}())
}
`;
}

/**
 * Adds \`mod name;\` and \`pub use name::name;\` to a mod.rs, each in sorted
 * order among its kind. Unchanged if the module is already there.
 */
export function addModule(modRs: string, name: string): string {
  const lines = modRs.split('\n');
  if (lines.some((l) => l.trim() === `mod ${name};`)) return modRs;
  const insertSorted = (prefix: string, line: string) => {
    const indexes = lines.map((l, i) => [l, i] as const).filter(([l]) => l.startsWith(prefix));
    if (indexes.length === 0) return false;
    const after = indexes.filter(([l]) => l < line);
    const at = after.length > 0 ? after[after.length - 1][1] + 1 : indexes[0][1];
    lines.splice(at, 0, line);
    return true;
  };
  if (!insertSorted('mod ', `mod ${name};`)) {
    lines.unshift(`mod ${name};`);
  }
  if (!insertSorted('pub use ', `pub use ${name}::${name};`)) {
    const lastMod = lines.map((l) => l.startsWith('mod ')).lastIndexOf(true);
    lines.splice(lastMod + 1, 0, '', `pub use ${name}::${name};`);
  }
  return lines.join('\n');
}
