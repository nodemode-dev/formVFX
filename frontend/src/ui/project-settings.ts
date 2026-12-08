import type { Ctx } from '../app/ctx';
import { RpcFailure } from '../engine/client';
import { Dialog } from './dialogs';
import { el, q, setClass, setText } from './dom';
import { t } from './i18n';

const tf = (english: string, vars: Record<string, string | number>): string => t(english).replace(/\{(\w+)\}/g, (all, k: string) => (k in vars ? String(vars[k]) : all));

interface Spaces {
  profiles: Array<{ id: string; name: string; working: boolean }>;
  ocio: { config: string; name?: string; spaces: Array<string | { name: string }>; displays: Array<{ name: string; views: string[] }>; roles?: Array<{ role: string; space: string }> };
}

type Settings = Record<string, unknown>;

const PAGES: Array<[string, string]> = [
  ['color', 'Color'],
  ['time', 'Time Display'],
  ['audio', 'Audio'],
  ['render', 'Video Rendering'],
  ['comp', 'Compositions'],
];

const RATES = [22050, 32000, 44100, 48000, 88200, 96000];

const option = (s: HTMLSelectElement, value: string, label: string): void => {
  s.appendChild(Object.assign(document.createElement('option'), { value, textContent: label }));
};

const sameOptions = (s: HTMLSelectElement, list: Array<[string, string]>): boolean =>
  s.options.length === list.length && list.every(([v, l], i) => s.options[i].value === v && s.options[i].textContent === l);

function fill(s: HTMLSelectElement, list: Array<[string, string]>, value: string): void {
  if (!sameOptions(s, list)) {
    s.replaceChildren();
    for (const [v, l] of list) option(s, v, l);
  }
  s.value = list.some(([v]) => v === value) ? value : list[0]?.[0] ?? '';
}

/** Project Settings (0.64.0): Color, Time Display, Audio, Video Rendering and Compositions pages, in the same
 *  `fx-cs` layout as Composition Settings, in place of the generated form. Colour spaces, displays and views come
 *  from `color.spaces`, so every choice is one the engine takes. Compositions holds the project's anchor, which
 *  Composition Settings starts from and a resize without an anchor uses. OK sends only what changed; a refusal from
 *  the engine is shown in the dialog, which stays open. */
export async function runProjectSettings(ctx: Ctx): Promise<unknown> {
  const s: Settings = { ...(ctx.store.state?.settings ?? {}) };
  let spaces: Spaces | null = null;
  try {
    spaces = await ctx.client.exec<Spaces>('color.spaces', {});
  } catch {
    spaces = null;
  }
  const d = new Dialog('Project Settings', 600);
  d.scrim.dataset.automationId = 'form.file.projectSettings';
  q<HTMLElement>(d.scrim, '.cv-dialog').classList.add('fx-cs');
  const tabs = el('<div class="cv-seg fx-cs-tabs fx-psd-tabs" role="tablist"></div>');
  const panes = el('<div class="fx-cs-panes"></div>');
  for (const [k, label] of PAGES) {
    const b = el<HTMLButtonElement>(`<button type="button" role="tab" data-tab="${k}" aria-selected="false"></button>`);
    setText(b, label);
    tabs.appendChild(b);
    panes.appendChild(el(`<div class="fx-cs-pane" data-pane="${k}" role="tabpanel" aria-hidden="true"></div>`));
  }
  d.body.append(el('<div class="fx-cs-head"></div>'), panes);
  q(d.body, '.fx-cs-head').appendChild(tabs);
  const pane = (k: string): HTMLElement => q(panes, `[data-pane="${k}"]`);
  const show = (k: string): void => {
    for (const b of Array.from(tabs.querySelectorAll<HTMLButtonElement>('[data-tab]'))) {
      const on = b.dataset.tab === k;
      setClass(b, 'is-on', on);
      b.setAttribute('aria-selected', String(on));
    }
    for (const p of Array.from(panes.querySelectorAll<HTMLElement>('[data-pane]'))) {
      const on = p.dataset.pane === k;
      setClass(p, 'is-active', on);
      p.setAttribute('aria-hidden', String(!on));
    }
  };
  tabs.addEventListener('click', (e) => {
    const b = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-tab]');
    if (b) show(b.dataset.tab as string);
  });
  show('color');
  const row = (host: HTMLElement, label: string, ...nodes: HTMLElement[]): HTMLElement => {
    const r = el('<div class="fx-cs-row"><span class="fx-cs-label"></span><div class="fx-cs-ctl"></div><span class="fx-cs-note"></span></div>');
    setText(q(r, '.fx-cs-label'), label);
    q(r, '.fx-cs-ctl').append(...nodes);
    host.appendChild(r);
    return r;
  };
  const note = (host: HTMLElement, text = ''): HTMLElement => {
    const p = el('<p class="fx-psd-note"></p>');
    setText(p, text);
    host.appendChild(p);
    return p;
  };
  const select = (name: string): HTMLSelectElement => el<HTMLSelectElement>(`<select class="fx-select fx-cs-wide" data-automation-id="form.file.projectSettings.${name}"></select>`);
  const check = (name: string, text: string): [HTMLInputElement, HTMLElement] => {
    const l = el(`<label class="fx-cs-check"><input type="checkbox" class="fx-check" data-automation-id="form.file.projectSettings.${name}"><span></span></label>`);
    setText(q(l, 'span'), text);
    return [q<HTMLInputElement>(l, 'input'), l];
  };

  const color = pane('color');
  const depth = select('bitDepth');
  for (const [v, l] of [['8', '8 bits per channel'], ['16', '16 bits per channel'], ['32', '32 bits per channel (float)']]) option(depth, v, l);
  depth.value = String(s.bitDepth ?? 8);
  row(color, 'Depth', depth);
  const engine = select('colorEngine');
  option(engine, 'profiles', 'formvfx colour profiles');
  option(engine, 'ocio', 'OCIO');
  engine.value = String(s.colorEngine ?? 'profiles');
  row(color, 'Color Engine', engine);
  const config = el<HTMLInputElement>('<input class="cv-input fx-cs-wide" type="text" spellcheck="false" placeholder="Built-in ACES config" data-automation-id="form.file.projectSettings.ocioConfig">');
  config.value = String(s.ocioConfig ?? '');
  const configRow = row(color, 'OCIO Config', config);
  const working = select('workingSpace');
  row(color, 'Working Space', working);
  const [linearize, linearizeLabel] = check('linearize', 'Linearize the working space');
  const linearRow = row(color, '', linearizeLabel);
  const [blend, blendLabel] = check('blendLinear', 'Blend colours using 1.0 gamma');
  row(color, '', blendLabel);
  linearize.checked = s.linearize === true;
  blend.checked = s.blendLinear === true;
  const display = select('display');
  const displayRow = row(color, 'Display', display);
  const view = select('view');
  const viewRow = row(color, 'View', view);
  const hdr = select('hdr');
  option(hdr, 'clip', 'Clip values above 1.0');
  option(hdr, 'toneMap', 'Tone map values above 1.0');
  hdr.value = String(s.hdr ?? 'clip');
  row(color, 'HDR', hdr);
  const output = select('outputSpace');
  row(color, 'Output Space', output);
  const colorNote = note(color);

  const time = pane('time');
  const display2 = select('timeDisplay');
  option(display2, 'timecode', 'Timecode');
  option(display2, 'frames', 'Frames');
  display2.value = String(s.timeDisplay ?? 'timecode');
  row(time, 'Time Display', display2);
  const start = select('frameStart');
  option(start, '0', 'Start numbering frames at 0');
  option(start, '1', 'Start numbering frames at 1');
  start.value = String(s.frameStart ?? 0);
  row(time, 'Frame Count', start);
  note(time, 'How the Timeline, the viewer and every time field show time. Frames counts from the start frame chosen here.');

  const audio = pane('audio');
  const rate = select('audioRate');
  for (const r of RATES) option(rate, String(r), `${(r / 1000).toFixed(r % 1000 ? 3 : 0).replace(/\.?0+$/, '')} kHz`);
  rate.value = String(s.audioRate ?? 48000);
  row(audio, 'Sample Rate', rate);
  note(audio, 'The rate the project mixes and previews audio at. Footage at another rate is resampled.');

  const render = pane('render');
  const renderer = select('renderer');
  option(renderer, 'gpu', 'GPU accelerated');
  option(renderer, 'cpu', 'CPU only');
  renderer.value = String(s.renderer ?? 'gpu');
  row(render, 'Renderer', renderer);
  note(render, 'GPU accelerated renders on the graphics card where it can and falls back to the CPU where it cannot. CPU only renders every frame on the processor.');

  const comps = pane('comp');
  const grid = el('<div class="fx-cs-anchor" role="radiogroup" aria-label="Anchor" data-automation-id="form.file.projectSettings.anchor"></div>');
  for (let i = 0; i < 9; i++) grid.appendChild(el(`<button type="button" class="fx-cs-anchor-cell" role="radio" data-anchor="${i}" aria-label="Anchor ${i + 1} of 9"></button>`));
  setText(q(row(comps, 'Anchor', grid), '.fx-cs-note'), 'Where layers stay when a composition changes size');
  note(comps, 'The anchor every composition in this project starts with. Composition Settings opens with it chosen, and a size change made without Composition Settings, such as from a script, uses it.');
  const a0 = Number(s.anchor);
  let anchor = Number.isInteger(a0) && a0 >= 0 && a0 <= 8 ? a0 : 4;
  const paint = (): void => {
    for (const b of Array.from(grid.querySelectorAll<HTMLButtonElement>('[data-anchor]'))) {
      const on = Number(b.dataset.anchor) === anchor;
      setClass(b, 'is-on', on);
      b.setAttribute('aria-checked', String(on));
    }
  };
  grid.addEventListener('click', (e) => {
    const b = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-anchor]');
    if (!b) return;
    anchor = Number(b.dataset.anchor);
    paint();
  });
  grid.addEventListener('keydown', (e) => {
    const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const k = step[e.key];
    if (!k) return;
    e.preventDefault();
    e.stopPropagation();
    anchor = Math.min(2, Math.max(0, Math.floor(anchor / 3) + k[1])) * 3 + Math.min(2, Math.max(0, (anchor % 3) + k[0]));
    paint();
    grid.querySelector<HTMLButtonElement>(`[data-anchor="${anchor}"]`)?.focus();
  });
  paint();

  const error = el('<p class="fx-psd-error" role="alert"></p>');
  d.body.appendChild(error);

  let want: string | null = null;
  const ocioNames = (): string[] => (spaces?.ocio.spaces ?? []).map((x) => (typeof x === 'string' ? x : x.name));
  const refresh = (): void => {
    const ocio = engine.value === 'ocio';
    for (const [r, n, on] of [[configRow, config, ocio], [linearRow, linearize, !ocio], [displayRow, display, ocio], [viewRow, view, ocio]] as Array<[HTMLElement, HTMLInputElement | HTMLSelectElement, boolean]>) {
      setClass(r, 'is-off', !on);
      if (n.disabled === on) n.disabled = !on;
    }
    const ws: Array<[string, string]> = ocio
      ? ocioNames().map((n) => [n, n])
      : [['none', 'None (not colour managed)'], ...(spaces?.profiles ?? []).filter((p) => p.working).map((p): [string, string] => [p.id, p.name])];
    fill(working, ws, want ?? String(working.value || s.workingSpace || ''));
    const outs: Array<[string, string]> = [['', 'Same as the working space'], ...(ocio ? ocioNames().map((n): [string, string] => [n, n]) : (spaces?.profiles ?? []).map((p): [string, string] => [p.id, p.name]))];
    fill(output, outs, String(output.value || s.outputSpace || ''));
    const ds = spaces?.ocio.displays ?? [];
    fill(display, ds.map((x): [string, string] => [x.name, x.name]), String(display.value || s.display || ''));
    const vs = ds.find((x) => x.name === display.value)?.views ?? [];
    fill(view, [['', 'Default view'], ...vs.map((v): [string, string] => [v, v])], String(view.value || s.view || ''));
    const own = spaces?.ocio.config && spaces.ocio.config !== 'built-in' ? spaces.ocio.config : '';
    setText(colorNote, ocio
      ? own
        ? tf('Colour is managed by OCIO with {config}. Footage is converted into the working space, and the viewer shows it through the display and view.', { config: own })
        : tf('Colour is managed by OCIO with the built-in {name} config. Footage is converted into the working space, and the viewer shows it through the display and view.', { name: spaces?.ocio.name ?? 'ACES' })
      : working.value === 'none'
        ? t('Colour is not managed: pixel values are used as they are.')
        : t('Footage is converted into the working space, and the viewer shows it through your monitor profile.'));
  };
  working.value = String(s.workingSpace ?? '');
  output.value = String(s.outputSpace ?? '');
  display.value = String(s.display ?? '');
  view.value = String(s.view ?? '');
  engine.addEventListener('change', () => {
    want = engine.value === 'ocio' ? spaces?.ocio.roles?.find((r) => r.role === 'scene_linear')?.space ?? '' : 'none';
    output.value = '';
    refresh();
    want = null;
  });
  display.addEventListener('change', refresh);
  working.addEventListener('change', refresh);
  refresh();

  const values = (): Settings => ({
    bitDepth: Number(depth.value), colorEngine: engine.value, ocioConfig: config.value.trim(), workingSpace: working.value, linearize: linearize.checked,
    blendLinear: blend.checked, display: display.value, view: view.value, hdr: hdr.value, outputSpace: output.value, timeDisplay: display2.value,
    frameStart: Number(start.value), audioRate: Number(rate.value), renderer: renderer.value, anchor,
  });
  const before = values();

  return new Promise((resolve) => {
    let done = false;
    const finish = (r: unknown): void => {
      if (done) return;
      done = true;
      d.close();
      d.scrim.remove();
      resolve(r);
    };
    d.onClose = () => finish(undefined);
    d.button('Cancel', 'ghost', () => finish(undefined));
    const ok = d.button('OK', 'primary', async () => {
      const now = values();
      const changed: Settings = {};
      for (const [k, v] of Object.entries(now)) if (v !== before[k]) changed[k] = v;
      if (engine.value !== 'ocio') {
        delete changed.display;
        delete changed.view;
        delete changed.ocioConfig;
      }
      if (!Object.keys(changed).length) {
        finish(undefined);
        return;
      }
      ok.disabled = true;
      try {
        const r = await ctx.client.exec('file.projectSettings', changed);
        finish(r);
      } catch (e) {
        ok.disabled = false;
        setText(error, e instanceof RpcFailure ? e.message : String(e));
      }
    });
    d.open(depth);
  });
}
