import type { UiState } from '../engine/types';
import { parseTimecode, timecode, frameOf } from '../engine/time';
import { Dialog } from './dialogs';
import { el, q, setClass, setDisabled, setHtml, setText } from './dom';
import { icon } from './icons';
import { colorToHex } from './widgets';
import {
  FRAME_RATES, LIMITS, aspectLabel, bitsPerChannel, bytesLabel, compParams, frameBytes, inRange, lockedPartner, matchPreset, rateLabel,
  type CompCatalog, type CompFields,
} from './comp-settings-model';

type Mode = 'new' | 'settings';

const ROW = (label: string, body: string, note = ''): string =>
  `<div class="fx-cs-row"><span class="fx-cs-label">${label}</span><div class="fx-cs-ctl">${body}</div><span class="fx-cs-note" data-note="${note}"></span></div>`;

const ANCHOR_CELLS = Array.from({ length: 9 }, (_, i) => `<button type="button" class="fx-cs-anchor-cell" data-anchor="${i}" aria-label="Anchor ${i + 1} of 9"></button>`).join('');

const BASIC = [
  ROW('Preset', '<select class="fx-select fx-cs-wide" data-f="preset"></select>'),
  ROW('Width', '<input class="cv-input fx-cs-num" data-f="width" inputmode="numeric" spellcheck="false"><span class="fx-cs-unit">px</span>', 'aspect'),
  ROW('Height', `<input class="cv-input fx-cs-num" data-f="height" inputmode="numeric" spellcheck="false"><span class="fx-cs-unit">px</span><button type="button" class="cv-icon-btn fx-cs-lock" data-f="lock" aria-pressed="false"></button>`, 'lock'),
  ROW('Pixel aspect', '<select class="fx-select fx-cs-wide" data-f="pixelAspect"></select>', 'frameAspect'),
  ROW('Frame rate', '<input class="cv-input fx-cs-num" data-f="frameRate" inputmode="decimal" spellcheck="false"><select class="fx-select fx-cs-rates" data-f="rates" aria-label="Common frame rates"></select>', 'fps'),
  ROW('Size in memory', '<span class="fx-cs-readout" data-f="memory"></span>'),
  ROW('Start timecode', '<input class="cv-input fx-cs-tc" data-f="startTime" spellcheck="false">', 'start'),
  ROW('Duration', '<input class="cv-input fx-cs-tc" data-f="duration" spellcheck="false">', 'duration'),
  ROW('Background', '<input type="color" class="fx-color fx-cs-swatch" data-f="background"><span class="fx-cs-readout" data-f="bgHex"></span>'),
].join('');

const ADVANCED = [
  ROW('Anchor', `<div class="fx-cs-anchor" data-f="anchor">${ANCHOR_CELLS}</div>`, 'anchor'),
  ROW('', '<label class="fx-cs-check"><input type="checkbox" class="fx-check" data-f="preserveFrameRate"><span>Keep this frame rate when nested or rendered</span></label>'),
  ROW('', '<label class="fx-cs-check"><input type="checkbox" class="fx-check" data-f="preserveResolution"><span>Keep full resolution when nested</span></label>'),
  '<div class="fx-cs-section">Motion blur</div>',
  ROW('Shutter angle', '<input class="cv-input fx-cs-num" data-f="shutterAngle" inputmode="decimal" spellcheck="false"><span class="fx-cs-unit">deg</span>'),
  ROW('Shutter phase', '<input class="cv-input fx-cs-num" data-f="shutterPhase" inputmode="decimal" spellcheck="false"><span class="fx-cs-unit">deg</span>'),
  ROW('Samples', '<input class="cv-input fx-cs-num" data-f="motionBlurSamples" inputmode="numeric" spellcheck="false"><span class="fx-cs-unit">per frame</span>'),
  ROW('Adaptive limit', '<input class="cv-input fx-cs-num" data-f="adaptiveSampleLimit" inputmode="numeric" spellcheck="false"><span class="fx-cs-unit">16 to 256</span>', 'adaptive'),
  '<div class="fx-cs-section">3D</div>',
  ROW('Renderer', '<select class="fx-select fx-cs-wide" data-f="renderer"><option value="classic3d">Classic 3D</option><option value="advanced3d">Advanced 3D (extrusion, materials)</option></select>'),
].join('');

function initialFields(mode: Mode, st: UiState | null): CompFields {
  const c = mode === 'settings' ? st?.comp : null;
  const count = st?.items.filter((i) => i.type === 'Composition').length ?? 0;
  return {
    name: c?.name ?? `Comp ${count + 1}`,
    width: c?.width ?? 1920,
    height: c?.height ?? 1080,
    pixelAspect: c?.pixelAspect ?? 1,
    frameRate: c?.frameRate ?? 30,
    startTime: c?.displayStart ?? 0,
    duration: c?.duration ?? 10,
    background: c ? colorToHex(c.background) : '#000000',
    anchor: projectAnchor(st),
    preserveFrameRate: c?.preserveFrameRate ?? false,
    preserveResolution: c?.preserveResolution ?? false,
    shutterAngle: c?.shutterAngle ?? 180,
    shutterPhase: c?.shutterPhase ?? -90,
    motionBlurSamples: c?.motionBlurSamples ?? 16,
    adaptiveSampleLimit: c?.adaptiveSampleLimit ?? 128,
    renderer: c?.renderer?.toLowerCase() === 'advanced3d' ? 'advanced3d' : 'classic3d',
  };
}

function projectAnchor(st: UiState | null): number {
  const a = Number(st?.settings?.anchor);
  return Number.isInteger(a) && a >= 0 && a <= 8 ? a : 4;
}

class CompSettingsDialog {
  private readonly dialog: Dialog;
  private readonly f: CompFields;
  private locked = true;
  private ratio = 1;
  private ratioSize: [number, number] = [1, 1];
  private readonly invalid = new Set<string>();
  private readonly ok: HTMLButtonElement;
  private done: ((r: Record<string, unknown> | null) => void) | null = null;

  constructor(private readonly mode: Mode, st: UiState | null, private readonly catalog: CompCatalog, private readonly bitDepth: string) {
    this.f = initialFields(mode, st);
    this.setRatio(this.f.width, this.f.height);
    this.dialog = new Dialog(mode === 'new' ? 'New Composition' : 'Composition Settings', 600);
    const root = q<HTMLElement>(this.dialog.scrim, '.cv-dialog');
    root.classList.add('fx-cs');
    this.dialog.scrim.dataset.automationId = `form.comp.${mode}`;
    this.dialog.body.append(el(`<div class="fx-cs-head">${ROW('Name', '<input class="cv-input fx-cs-wide" data-f="name" spellcheck="false">')}<div class="cv-seg fx-cs-tabs" role="tablist"><button type="button" role="tab" data-tab="basic" class="is-on" aria-selected="true">Basic</button><button type="button" role="tab" data-tab="advanced" aria-selected="false">Advanced</button></div></div>`));
    this.dialog.body.append(el(`<div class="fx-cs-panes"><div class="fx-cs-pane is-active" data-pane="basic" role="tabpanel" aria-hidden="false">${BASIC}</div><div class="fx-cs-pane" data-pane="advanced" role="tabpanel" aria-hidden="true">${ADVANCED}</div></div>`));
    this.fillOptions();
    this.bind();
    this.writeAll();
    this.dialog.onClose = () => this.finish(null);
    this.dialog.button('Cancel', 'ghost', () => this.finish(null));
    this.ok = this.dialog.button('OK', 'primary', () => this.submit());
    this.dialog.scrim.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) {
        e.preventDefault();
        this.submit();
      }
    });
  }

  open(): Promise<Record<string, unknown> | null> {
    return new Promise((resolve) => {
      this.done = resolve;
      this.dialog.open(this.node<HTMLInputElement>('name'));
      this.node<HTMLInputElement>('name').select();
    });
  }

  private node<T extends HTMLElement = HTMLElement>(name: string): T {
    return q<T>(this.dialog.scrim, `[data-f="${name}"]`);
  }

  private note(name: string): HTMLElement {
    return q(this.dialog.scrim, `[data-note="${name}"]`);
  }

  private fillOptions(): void {
    const preset = this.node<HTMLSelectElement>('preset');
    preset.append(new Option('Custom', 'custom'), ...this.catalog.presets.map((p) => new Option(p.name, p.id)));
    const par = this.node<HTMLSelectElement>('pixelAspect');
    const known = this.catalog.pixelAspects.some((p) => Math.abs(p.value - this.f.pixelAspect) < 1e-3);
    const pars = known ? this.catalog.pixelAspects : [...this.catalog.pixelAspects, { value: this.f.pixelAspect, name: `Custom (${this.f.pixelAspect})` }];
    par.append(...pars.map((p) => new Option(p.name, String(p.value))));
    const rates = this.node<HTMLSelectElement>('rates');
    rates.append(new Option('', ''), ...FRAME_RATES.map((r) => new Option(rateLabel(r), String(r))));
    for (const [name, id] of [['name', 'name'], ['width', 'width'], ['height', 'height'], ['frameRate', 'frameRate'], ['startTime', 'startTime'], ['duration', 'duration'], ['background', 'background'], ['shutterAngle', 'shutterAngle'], ['shutterPhase', 'shutterPhase'], ['motionBlurSamples', 'motionBlurSamples'], ['adaptiveSampleLimit', 'adaptiveSampleLimit'], ['anchor', 'anchor'], ['renderer', 'renderer'], ['preset', 'preset'], ['pixelAspect', 'pixelAspect'], ['preserveFrameRate', 'preserveFrameRate'], ['preserveResolution', 'preserveResolution']]) {
      this.node(name).dataset.automationId = `form.comp.${this.mode}.${id}`;
    }
    if (this.mode === 'new') setClass(q(this.dialog.scrim, '[data-f="anchor"]').closest('.fx-cs-row'), 'is-off', true);
  }

  private bind(): void {
    for (const b of this.dialog.scrim.querySelectorAll<HTMLButtonElement>('[data-tab]')) b.addEventListener('click', () => this.showTab(b.dataset.tab ?? 'basic'));
    this.node<HTMLInputElement>('name').addEventListener('input', (e) => { this.f.name = (e.target as HTMLInputElement).value; });
    this.node<HTMLSelectElement>('preset').addEventListener('change', (e) => this.applyPreset((e.target as HTMLSelectElement).value));
    this.number('width', LIMITS.size, true, (v) => this.setSize('width', v));
    this.number('height', LIMITS.size, true, (v) => this.setSize('height', v));
    this.number('frameRate', LIMITS.frameRate, false, (v) => { this.f.frameRate = v; this.syncDerived(); });
    this.number('shutterAngle', LIMITS.shutterAngle, false, (v) => { this.f.shutterAngle = v; });
    this.number('shutterPhase', LIMITS.shutterPhase, false, (v) => { this.f.shutterPhase = v; });
    this.number('motionBlurSamples', LIMITS.samples, true, (v) => { this.f.motionBlurSamples = v; });
    this.number('adaptiveSampleLimit', LIMITS.adaptiveSamples, true, (v) => { this.f.adaptiveSampleLimit = v; });
    this.node('lock').addEventListener('click', () => { this.locked = !this.locked; this.setRatio(this.f.width, this.f.height); this.syncDerived(); });
    this.node<HTMLSelectElement>('pixelAspect').addEventListener('change', (e) => { this.f.pixelAspect = Number((e.target as HTMLSelectElement).value); this.syncDerived(); });
    this.node<HTMLSelectElement>('rates').addEventListener('change', (e) => {
      const s = e.target as HTMLSelectElement;
      if (!s.value) return;
      this.f.frameRate = Number(s.value);
      this.node<HTMLInputElement>('frameRate').value = rateLabel(this.f.frameRate);
      this.clearInvalid('frameRate');
      this.syncDerived();
    });
    this.timecodeField('startTime', true);
    this.timecodeField('duration', false);
    this.node<HTMLInputElement>('background').addEventListener('input', (e) => { this.f.background = (e.target as HTMLInputElement).value; setText(this.node('bgHex'), this.f.background.toUpperCase()); });
    this.node<HTMLSelectElement>('renderer').addEventListener('change', (e) => { this.f.renderer = (e.target as HTMLSelectElement).value === 'advanced3d' ? 'advanced3d' : 'classic3d'; });
    this.node<HTMLInputElement>('preserveFrameRate').addEventListener('change', (e) => { this.f.preserveFrameRate = (e.target as HTMLInputElement).checked; });
    this.node<HTMLInputElement>('preserveResolution').addEventListener('change', (e) => { this.f.preserveResolution = (e.target as HTMLInputElement).checked; });
    for (const b of this.dialog.scrim.querySelectorAll<HTMLButtonElement>('[data-anchor]')) b.addEventListener('click', () => { this.f.anchor = Number(b.dataset.anchor); this.syncDerived(); });
    this.node('anchor').addEventListener('keydown', (e) => {
      const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
      const k = step[e.key];
      if (!k) return;
      e.preventDefault();
      e.stopPropagation();
      const a = this.f.anchor;
      this.f.anchor = Math.min(2, Math.max(0, Math.floor(a / 3) + k[1])) * 3 + Math.min(2, Math.max(0, (a % 3) + k[0]));
      this.syncDerived();
      this.dialog.scrim.querySelector<HTMLButtonElement>(`[data-anchor="${this.f.anchor}"]`)?.focus();
    });
  }

  private number(name: string, range: readonly [number, number], integer: boolean, set: (v: number) => void): void {
    this.node<HTMLInputElement>(name).addEventListener('input', (e) => {
      const raw = (e.target as HTMLInputElement).value.trim();
      const v = Number(raw);
      if (!raw || !inRange(v, range) || (integer && !Number.isInteger(v))) return this.markInvalid(name);
      this.clearInvalid(name);
      set(v);
    });
  }

  private timecodeField(name: 'startTime' | 'duration', allowZero: boolean): void {
    const input = this.node<HTMLInputElement>(name);
    input.addEventListener('input', () => {
      const t = parseTimecode(input.value, this.f.frameRate);
      if (t === null || t < 0 || (!allowZero && t <= 0)) return this.markInvalid(name);
      this.clearInvalid(name);
      this.f[name] = t;
      this.syncDerived();
    });
    input.addEventListener('blur', () => { if (!this.invalid.has(name)) input.value = timecode(this.f[name], this.f.frameRate); });
  }

  private setRatio(w: number, h: number): void {
    this.ratio = w / h;
    this.ratioSize = [w, h];
  }

  private markInvalid(name: string): void {
    this.invalid.add(name);
    setClass(this.node(name), 'is-invalid', true);
    setDisabled(this.ok, true);
  }

  private clearInvalid(name: string): void {
    this.invalid.delete(name);
    setClass(this.node(name), 'is-invalid', false);
    setDisabled(this.ok, this.invalid.size > 0);
  }

  private setSize(which: 'width' | 'height', v: number): void {
    this.f[which] = v;
    if (this.locked) {
      const other = which === 'width' ? 'height' : 'width';
      this.f[other] = lockedPartner(which, v, this.ratio);
      this.node<HTMLInputElement>(other).value = String(this.f[other]);
      this.clearInvalid(other);
    } else this.setRatio(this.f.width, this.f.height);
    this.syncDerived();
  }

  private applyPreset(id: string): void {
    const p = this.catalog.presets.find((x) => x.id === id);
    if (!p) return;
    Object.assign(this.f, { width: p.width, height: p.height, pixelAspect: p.pixelAspect, frameRate: p.frameRate });
    this.setRatio(p.width, p.height);
    for (const n of ['width', 'height', 'frameRate']) this.clearInvalid(n);
    this.writeAll();
  }

  private showTab(tab: string): void {
    for (const b of this.dialog.scrim.querySelectorAll<HTMLButtonElement>('[data-tab]')) {
      const on = b.dataset.tab === tab;
      setClass(b, 'is-on', on);
      b.setAttribute('aria-selected', String(on));
    }
    for (const p of this.dialog.scrim.querySelectorAll<HTMLElement>('[data-pane]')) {
      const on = p.dataset.pane === tab;
      setClass(p, 'is-active', on);
      p.setAttribute('aria-hidden', String(!on));
    }
  }

  private writeAll(): void {
    const f = this.f;
    this.node<HTMLInputElement>('name').value = f.name;
    this.node<HTMLInputElement>('width').value = String(f.width);
    this.node<HTMLInputElement>('height').value = String(f.height);
    this.node<HTMLInputElement>('frameRate').value = rateLabel(f.frameRate);
    this.node<HTMLInputElement>('startTime').value = timecode(f.startTime, f.frameRate);
    this.node<HTMLInputElement>('duration').value = timecode(f.duration, f.frameRate);
    this.node<HTMLInputElement>('background').value = f.background;
    setText(this.node('bgHex'), f.background.toUpperCase());
    this.node<HTMLInputElement>('shutterAngle').value = String(f.shutterAngle);
    this.node<HTMLInputElement>('shutterPhase').value = String(f.shutterPhase);
    this.node<HTMLInputElement>('motionBlurSamples').value = String(f.motionBlurSamples);
    this.node<HTMLInputElement>('adaptiveSampleLimit').value = String(f.adaptiveSampleLimit);
    this.node<HTMLInputElement>('preserveFrameRate').checked = f.preserveFrameRate;
    this.node<HTMLInputElement>('preserveResolution').checked = f.preserveResolution;
    this.node<HTMLSelectElement>('renderer').value = f.renderer;
    this.syncDerived();
  }

  private syncDerived(): void {
    const f = this.f;
    this.node<HTMLSelectElement>('preset').value = matchPreset(this.catalog.presets, f);
    this.node<HTMLSelectElement>('pixelAspect').value = String(this.catalog.pixelAspects.find((p) => Math.abs(p.value - f.pixelAspect) < 1e-3)?.value ?? f.pixelAspect);
    const rates = this.node<HTMLSelectElement>('rates');
    rates.value = FRAME_RATES.some((r) => Math.abs(r - f.frameRate) < 1e-3) ? String(FRAME_RATES.find((r) => Math.abs(r - f.frameRate) < 1e-3)) : '';
    const lock = this.node<HTMLButtonElement>('lock');
    setHtml(lock, icon(this.locked ? 'link' : 'unlink', 14), this.locked ? 'on' : 'off');
    lock.setAttribute('aria-pressed', String(this.locked));
    lock.title = this.locked ? 'Width and height keep their ratio. Click to change them separately.' : 'Width and height change separately. Click to keep their ratio.';
    setText(this.note('aspect'), `Pixels ${aspectLabel(f.width, f.height)}`);
    setText(this.note('lock'), this.locked ? `Ratio locked to ${aspectLabel(this.ratioSize[0], this.ratioSize[1])}` : 'Ratio unlocked');
    setText(this.note('frameAspect'), `Frame ${aspectLabel(f.width, f.height, f.pixelAspect)}`);
    setText(this.note('fps'), 'frames per second');
    setText(this.node('memory'), `${f.width} x ${f.height}, ${bytesLabel(frameBytes(f.width, f.height, this.bitDepth))} per ${bitsPerChannel(this.bitDepth)} bpc frame`);
    setText(this.note('start'), `Base ${Math.round(f.frameRate)}`);
    setText(this.note('duration'), `${frameOf(f.duration, f.frameRate)} frames`);
    setText(this.note('anchor'), this.mode === 'new' ? 'Used when resizing an existing composition' : 'Where layers stay when the size changes');
    setText(this.note('adaptive'), '2D layers sample more as they move faster');
    for (const b of this.dialog.scrim.querySelectorAll<HTMLButtonElement>('[data-anchor]')) {
      const on = Number(b.dataset.anchor) === f.anchor;
      setClass(b, 'is-on', on);
      b.setAttribute('aria-pressed', String(on));
    }
  }

  private submit(): void {
    if (this.invalid.size) return;
    this.finish(compParams(this.f, this.mode));
  }

  private finish(r: Record<string, unknown> | null): void {
    const done = this.done;
    if (!done) return;
    this.done = null;
    this.dialog.close();
    this.dialog.scrim.remove();
    done(r);
  }
}

export async function compSettingsDialog(mode: Mode, st: UiState | null, loadCatalog: () => Promise<CompCatalog>): Promise<Record<string, unknown> | null> {
  const catalog = await loadCatalog().catch((): CompCatalog => ({ presets: [], pixelAspects: [{ value: 1, name: 'Square Pixels' }] }));
  return new CompSettingsDialog(mode, st, catalog, st?.bitDepth ?? '8').open();
}
