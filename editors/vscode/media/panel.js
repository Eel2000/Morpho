// The component panel's webview: a toolbar, then one card per variant with
// its live frame. Mouse and wheel input go back to the preview.
(function () {
  'use strict';
  const vscode = acquireVsCodeApi();
  const toolbar = document.getElementById('toolbar');
  const status = document.getElementById('status');
  const grid = document.getElementById('grid');

  /** Cards by variant key: {root, canvas, label, error, logical}. */
  const cards = new Map();
  let state = { status: 'building', settings: null, devices: [], variants: [], errors: '' };
  let zoom = 'fit';

  const FONT_SCALES = [0.85, 1, 1.15, 1.3, 1.5, 2];
  const ZOOMS = [['fit', 'Fit'], ['0.5', '50%'], ['0.75', '75%'], ['1', '100%']];

  function element(tag, attrs, ...children) {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
      else if (v !== undefined && v !== null) el.setAttribute(k, v);
    }
    for (const c of children) el.append(c);
    return el;
  }

  function select(title, options, value, onChange) {
    const el = element('select', { title, onchange: (e) => onChange(e.target.value) });
    for (const [v, label] of options) {
      const o = element('option', { value: String(v) }, label);
      if (String(v) === String(value)) o.selected = true;
      el.append(o);
    }
    return el;
  }

  function segmented(title, options, value, onChange) {
    const group = element('div', { class: 'segmented', role: 'group', 'aria-label': title, title });
    for (const [v, label] of options) {
      const b = element('button', { class: v === value ? 'on' : '', onclick: () => onChange(v) }, label);
      group.append(b);
    }
    return group;
  }

  function change(patch) {
    vscode.postMessage({ type: 'settings', settings: patch });
  }

  function renderToolbar() {
    const s = state.settings;
    toolbar.replaceChildren();
    if (!s) return;
    const devices = state.devices.length
      ? state.devices.map((d) => [d.id, `${d.name} · ${d.width}×${d.height}`])
      : [[s.device, s.device]];
    toolbar.append(
      select('Device', devices, s.device, (device) => change({ device })),
      segmented('Theme', [['light', 'Light'], ['dark', 'Dark'], ['both', 'Both']], s.theme, (theme) => change({ theme })),
      segmented(
        'Look',
        [['auto', 'Device'], ['material', 'Material'], ['cupertino', 'Cupertino'], ['both', 'Both']],
        s.look,
        (look) => change({ look }),
      ),
      select('Font scale', FONT_SCALES.map((f) => [f, `Aa ${Math.round(f * 100)}%`]), s.fontScale, (f) =>
        change({ fontScale: Number(f) }),
      ),
      select('Zoom', ZOOMS, zoom, (z) => {
        zoom = z;
        layout();
      }),
      element('button', { class: 'icon', title: 'Rebuild', onclick: () => vscode.postMessage({ type: 'refresh' }) }, '⟳'),
    );
  }

  function renderStatus() {
    status.replaceChildren();
    status.className = state.status;
    if (state.status === 'building') {
      status.append(element('span', { class: 'spinner' }), ' Building the previews…');
    } else if (state.status === 'failed') {
      status.append(element('pre', {}, state.errors || 'The build failed.'));
    } else if (state.variants.length === 0) {
      status.append(`No #[preview] for ${state.component} in this build.`);
    }
    grid.classList.toggle('stale', state.status !== 'ready');
  }

  function card(v) {
    const canvas = element('canvas', { tabindex: '0', 'aria-label': `Preview: ${v.label}` });
    const label = element('span', { class: 'label' }, v.label);
    const source = element(
      'a',
      { href: '#', title: `${v.file}:${v.line}`, onclick: (e) => {
        e.preventDefault();
        vscode.postMessage({ type: 'reveal', file: v.file, line: v.line });
      } },
      '↗',
    );
    const error = element('pre', { class: 'panic', hidden: '' });
    const root = element('section', { class: 'card' }, element('header', {}, label, source), canvas, error);
    const c = { root, canvas, label, error, logical: null, key: v.key };
    input(c);
    return c;
  }

  function renderCards() {
    const keys = new Set(state.variants.map((v) => v.key));
    for (const [key, c] of cards) {
      if (!keys.has(key)) {
        c.root.remove();
        cards.delete(key);
      }
    }
    for (const v of state.variants) {
      let c = cards.get(v.key);
      if (!c) {
        c = card(v);
        cards.set(v.key, c);
      }
      c.label.textContent = v.label;
      grid.append(c.root); // keeps the variants' order
    }
    layout();
  }

  /** Sizes each canvas: its logical size times the zoom. */
  function layout() {
    let factor = Number(zoom);
    if (zoom === 'fit') {
      const tallest = Math.max(1, ...[...cards.values()].map((c) => (c.logical ? c.logical[1] : 0)));
      const room = window.innerHeight - toolbar.offsetHeight - 70;
      factor = Math.max(0.2, Math.min(1, room / tallest));
    }
    for (const c of cards.values()) {
      if (!c.logical) continue;
      c.canvas.style.width = `${c.logical[0] * factor}px`;
      c.canvas.style.height = `${c.logical[1] * factor}px`;
    }
  }

  function drawFrame(m) {
    const c = cards.get(m.key);
    if (!c) return;
    const { width, height, pixels } = window.qoiDecode(window.fromBase64(m.data));
    if (c.canvas.width !== width || c.canvas.height !== height) {
      c.canvas.width = width;
      c.canvas.height = height;
    }
    const first = !c.logical || c.logical[0] !== m.logical[0] || c.logical[1] !== m.logical[1];
    c.logical = m.logical;
    c.canvas.getContext('2d').putImageData(new ImageData(pixels, width, height), 0, 0);
    c.error.hidden = true;
    if (first) layout();
  }

  /** Pointer and wheel on a canvas, in the preview's logical pixels. */
  function input(c) {
    const at = (e) => {
      const r = c.canvas.getBoundingClientRect();
      const [w, h] = c.logical || [r.width, r.height];
      return { x: ((e.clientX - r.left) / r.width) * w, y: ((e.clientY - r.top) / r.height) * h };
    };
    const send = (kind, e) => vscode.postMessage({ type: 'pointer', key: c.key, kind, ...at(e) });
    let down = false;
    c.canvas.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      down = true;
      c.canvas.setPointerCapture(e.pointerId);
      c.canvas.focus();
      send('down', e);
    });
    c.canvas.addEventListener('pointermove', (e) => send('move', e));
    c.canvas.addEventListener('pointerup', (e) => {
      if (!down) return;
      down = false;
      send('up', e);
    });
    c.canvas.addEventListener('pointercancel', (e) => {
      down = false;
      send('cancel', e);
    });
    c.canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const r = c.canvas.getBoundingClientRect();
        const ratio = c.logical ? c.logical[0] / r.width : 1;
        vscode.postMessage({ type: 'wheel', key: c.key, ...at(e), dx: -e.deltaX * ratio, dy: -e.deltaY * ratio });
      },
      { passive: false },
    );
    c.canvas.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') vscode.postMessage({ type: 'back', key: c.key });
    });
  }

  window.addEventListener('message', (event) => {
    const m = event.data;
    switch (m.type) {
      case 'state':
        state = m;
        renderToolbar();
        renderStatus();
        renderCards();
        break;
      case 'frame':
        drawFrame(m);
        break;
      case 'panic': {
        const c = cards.get(m.key);
        if (c) {
          c.error.textContent = `panicked: ${m.message}`;
          c.error.hidden = false;
        }
        break;
      }
    }
  });
  window.addEventListener('resize', layout);
  vscode.postMessage({ type: 'ready', dpr: window.devicePixelRatio || 1 });
})();
