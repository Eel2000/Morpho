import { strict as assert } from 'node:assert';
import { test } from 'node:test';

import {
  buildErrors,
  componentOf,
  DEFAULT_SETTINGS,
  findPreviewFunctions,
  groupByComponent,
  packageName,
  parsePortLine,
  PreviewInfo,
  sessionSettings,
  variants,
} from '../model';
import { addModule, componentFile, isSnakeCase, pageFile, title } from '../templates';
// eslint-disable-next-line @typescript-eslint/no-var-requires
const { qoiDecode } = require('../../media/qoi.js');

function preview(fields: Partial<PreviewInfo>): PreviewInfo {
  return {
    id: 0,
    component: 'row',
    name: 'row_preview',
    function: 'row_preview',
    module: 'app',
    file: 'src/row.rs',
    line: 1,
    device: null,
    size: null,
    dark: null,
    look: null,
    font_scale: null,
    ...fields,
  };
}

test('previews group by component, in source order', () => {
  const groups = groupByComponent([
    preview({ id: 2, component: 'chip', file: 'src/chip.rs', line: 9 }),
    preview({ id: 1, component: 'row', line: 20, name: 'Dark' }),
    preview({ id: 0, component: 'row', line: 10 }),
  ]);
  assert.deepEqual([...groups.keys()], ['chip', 'row']);
  assert.deepEqual(groups.get('row')!.map((p) => p.id), [0, 1]);
});

test('both themes and both looks multiply what a preview leaves open', () => {
  const free = preview({});
  const fixed = preview({ name: 'Dark', dark: true, look: 'cupertino' });
  const all = variants([free, fixed], { ...DEFAULT_SETTINGS, theme: 'both', look: 'both' });
  assert.equal(all.length, 5);
  assert.deepEqual(
    all.map((v) => v.label),
    [
      'row_preview · Light · Material',
      'row_preview · Dark · Material',
      'row_preview · Light · Cupertino',
      'row_preview · Dark · Cupertino',
      'Dark',
    ],
  );
  assert.equal(new Set(all.map((v) => v.key)).size, 5);
  const one = variants([free], DEFAULT_SETTINGS);
  assert.equal(one.length, 1);
  assert.equal(one[0].label, 'row_preview');
});

test('session settings follow the toolbar unless the variant fixes them', () => {
  const [v] = variants([preview({})], { ...DEFAULT_SETTINGS, theme: 'dark', look: 'cupertino' });
  assert.deepEqual(sessionSettings(v, { ...DEFAULT_SETTINGS, theme: 'dark', look: 'cupertino' }, 2), {
    device: 'pixel-8',
    dark: true,
    font_scale: 1,
    scale: 2,
    look: 'cupertino',
  });
  const [auto] = variants([preview({})], DEFAULT_SETTINGS);
  assert.equal(sessionSettings(auto, DEFAULT_SETTINGS, 1).look, undefined);
});

test('the port line, names and errors are read', () => {
  assert.deepEqual(parsePortLine('MORPHO_PREVIEW_PORT 51234 00ffab\n'), { port: 51234, token: '00ffab' });
  assert.equal(parsePortLine('Compiling gallery'), undefined);
  assert.equal(componentOf('todo_row_preview'), 'todo_row');
  assert.equal(componentOf('preview_todo_row'), 'todo_row');
  assert.equal(componentOf('preview'), 'preview');
  assert.equal(packageName('[workspace]\nname = "x"\n[package]\nname = "my_app"\n'), 'my_app');
  assert.equal(
    buildErrors('   Compiling a\nerror[E0425]: cannot find value `x`\n --> src/lib.rs:3:5\n'),
    'error[E0425]: cannot find value `x`\n --> src/lib.rs:3:5',
  );
});

test('preview functions are found for CodeLens', () => {
  const source = [
    'pub fn card() {}',
    '',
    '/// Shown light and dark.',
    '#[preview(width = 360, height = 120)]',
    '#[preview(name = "Dark", dark)]',
    'fn card_preview() -> impl View {',
    '}',
    '#[morpho_ui::preview(component = "list")]',
    'pub fn rows() -> impl View {}',
    '#[component]',
    'fn not_a_preview() {}',
  ].join('\n');
  assert.deepEqual(findPreviewFunctions(source), [
    { name: 'card_preview', line: 3, component: 'card', count: 2 },
    { name: 'rows', line: 7, component: 'list', count: 1 },
  ]);
});

test('templates write a component and a page, and add them to mod.rs', () => {
  assert.ok(isSnakeCase('todo_row'));
  assert.ok(!isSnakeCase('TodoRow') && !isSnakeCase('fn') && !isSnakeCase('1x'));
  assert.equal(title('todo_row'), 'Todo row');
  assert.match(componentFile('todo_row'), /pub fn todo_row\(label: String\)/);
  assert.match(componentFile('todo_row'), /#\[preview\(name = "Dark"/);
  assert.match(pageFile('settings'), /navigation_stack\(settings\(\)\)/);
  const mod = 'mod details;\nmod home;\n\npub use details::details;\npub use home::home;\n';
  assert.equal(
    addModule(mod, 'gallery'),
    'mod details;\nmod gallery;\nmod home;\n\npub use details::details;\npub use gallery::gallery;\npub use home::home;\n',
  );
  assert.equal(addModule(mod, 'home'), mod);
  assert.equal(addModule('', 'card'), 'mod card;\n\npub use card::card;\n');
});

test('the webview decodes QOI frames', () => {
  // 2 x 2: an RGB pixel, a run of one more, an index back to it, a diff.
  const bytes = new Uint8Array([
    0x71, 0x6f, 0x69, 0x66, 0, 0, 0, 2, 0, 0, 0, 2, 4, 0,
    0xfe, 10, 20, 30, // RGB
    0xc0, // run of 1
    0x40 | (3 << 4) | (2 << 2) | 1, // diff: r+1, g+0, b-1
    0x09, // index of (10, 20, 30, 255)
    0, 0, 0, 0, 0, 0, 0, 1,
  ]);
  const { width, height, pixels } = qoiDecode(bytes);
  assert.equal(width, 2);
  assert.equal(height, 2);
  assert.deepEqual(
    Array.from(pixels),
    [10, 20, 30, 255, 10, 20, 30, 255, 11, 20, 29, 255, 10, 20, 30, 255],
  );
});

test('adb and simctl lists become run targets', () => {
  // eslint-disable-next-line @typescript-eslint/no-var-requires
  const { parseAdb, parseSimctl } = require('../devices');
  assert.deepEqual(
    parseAdb('List of devices attached\nR58N device usb:1 product:a15 model:SM_A155F device:a15\nemulator-5554 offline\n'),
    [{ platform: 'android', id: 'R58N', name: 'SM A155F (R58N)' }],
  );
  const simctl = JSON.stringify({
    devices: {
      'iOS-17': [
        { name: 'iPhone 15', udid: 'A', state: 'Shutdown' },
        { name: 'iPhone 15 Pro', udid: 'B', state: 'Booted' },
      ],
    },
  });
  assert.deepEqual(
    parseSimctl(simctl).map((t: { id: string }) => t.id),
    ['B', 'A'],
  );
  assert.deepEqual(parseSimctl('not json'), []);
});

test('lifecycle actions become CLI arguments', () => {
  // eslint-disable-next-line @typescript-eslint/no-var-requires
  const { cliArgs, ACTIONS, quote } = require('../actions');
  const phone = { platform: 'android', id: 'R58N', name: 'A15' };
  const sim = { platform: 'ios', id: '', name: 'iOS simulator' };
  assert.deepEqual(cliArgs('start', 'shop', phone), ['android', 'run', '--app', 'shop', '--serial', 'R58N']);
  assert.deepEqual(cliArgs('debug', 'shop', phone), ['android', 'run', '--app', 'shop', '--serial', 'R58N', '--debug']);
  assert.deepEqual(cliArgs('watch', 'shop', sim), ['ios', 'run', '--app', 'shop', '--watch']);
  assert.deepEqual(cliArgs('build', 'shop', sim), ['ios', 'build', '--app', 'shop']);
  assert.deepEqual(cliArgs('release', 'shop', phone), ['android', 'release', '--app', 'shop']);
  assert.deepEqual(cliArgs('release', 'shop', sim), ['ios', 'build', '--app', 'shop', '--release']);
  assert.deepEqual(cliArgs('start', 'shop'), ['android', 'run', '--app', 'shop']);
  assert.deepEqual(cliArgs('desktopWatch', 'shop'), ['preview', '--app', 'shop', '--watch']);
  assert.deepEqual(cliArgs('doctor', 'shop', phone), ['doctor']);
  assert.equal(ACTIONS.build.longRunning, false);
  assert.equal(quote('--app'), '--app');
  assert.equal(quote('/my apps/x'), '"/my apps/x"');
});

test('the debug server line becomes a CodeLLDB attach', () => {
  // eslint-disable-next-line @typescript-eslint/no-var-requires
  const { parseDebugLine, debugServerArgs, lldbAttachConfig } = require('../actions');
  const line =
    'MORPHO_DEBUG {"platform":"android","pid":4242,"serial":"emulator-5554","package":"dev.morpho.shop",' +
    '"initCommands":["platform select remote-android","platform connect unix-abstract-connect://emulator-5554/dev.morpho.shop/lldb.sock"]}';
  const info = parseDebugLine(line);
  assert.equal(info.pid, 4242);
  assert.equal(parseDebugLine('Compiling shop'), undefined);
  assert.equal(parseDebugLine('MORPHO_DEBUG {"pid":0,"initCommands":[]}'), undefined);
  assert.equal(parseDebugLine('MORPHO_DEBUG not json'), undefined);
  const config = lldbAttachConfig(info, 'Morpho: shop', 's1');
  assert.equal(config.type, 'lldb');
  assert.equal(config.request, 'attach');
  assert.equal(config.pid, 4242);
  assert.deepEqual(config.initCommands, info.initCommands);
  assert.deepEqual(
    debugServerArgs('shop', { platform: 'ios', id: 'ABC', name: 'iPhone' }),
    ['ios', 'run', '--app', 'shop', '--device', 'ABC', '--debug-server'],
  );
});
