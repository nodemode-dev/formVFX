import type { Ctx } from '../app/ctx';
import type { LayerRow, UiState } from '../engine/types';
import { el, q, setClass } from './dom';
import { enhanceSelect } from './dropdown';
import { icon } from './icons';
import { contextMenu, type PopupEntry } from './popup';
import { Scrub, Swatch } from './widgets';

type Doc = Record<string, unknown>;
type Family = { family: string; styles?: string[] };

const OPENTYPE: Array<[string, string, string]> = [
  ['discretionaryLigatures', 'dlig', 'Discretionary Ligatures'],
  ['contextualAlternates', 'calt', 'Contextual Alternates'],
  ['stylisticAlternates', 'salt', 'Stylistic Alternates'],
  ['swash', 'swsh', 'Swash'],
  ['titling', 'titl', 'Titling Alternates'],
  ['ordinals', 'ordn', 'Ordinals'],
  ['fractions', 'frac', 'Fractions'],
  ['allSmallCaps', 'c2sc', 'All Small Caps'],
];

const STYLE_BUTTONS: Array<[string, string, string]> = [
  ['fauxBold', 'Faux Bold', '<b>T</b>'],
  ['fauxItalic', 'Faux Italic', '<i>T</i>'],
  ['allCaps', 'All Caps', 'TT'],
  ['smallCaps', 'Small Caps', 'T<small>T</small>'],
  ['superscript', 'Superscript', 'T<sup>1</sup>'],
  ['subscript', 'Subscript', 'T<sub>1</sub>'],
];

export function textDocOf(st: UiState, id: number): Doc | null {
  const tree = st.trees[String(id)];
  if (!tree) return null;
  let doc: Doc | null = null;
  const find = (g: { children: unknown[] }): void => {
    for (const c of g.children as Array<{ k: string; match: string; doc?: Doc; children?: unknown[] }>) {
      if (c.k === 'p' && c.match === 'sourceText' && c.doc) doc = c.doc;
      if (c.k === 'g' && c.children) find(c as { children: unknown[] });
    }
  };
  find(tree);
  return doc;
}

/** The text controls of the Character panel and of the Properties panel's Text section (0.63.0). Each control is built
 *  once; `layout` places them in the order its host wants, and `sync` writes only values that changed. */
export class TextControls {
  readonly parts: Record<string, HTMLElement> = {};
  private fonts: Family[] = [];
  private fontsState: 'none' | 'asking' | 'done' = 'none';
  private merge: string | null = null;
  private doc: Doc | null = null;
  private readonly family: HTMLSelectElement;
  private readonly style: HTMLSelectElement;
  private readonly kerning: HTMLSelectElement;
  private readonly order: HTMLSelectElement;
  private readonly scrubs: Record<string, Scrub> = {};
  private readonly fill: Swatch;
  private readonly strokeColor: Swatch;
  private readonly applyFill: HTMLInputElement;
  private readonly applyStroke: HTMLInputElement;
  private readonly ligatures: HTMLInputElement;
  private readonly owner: string;

  constructor(private readonly ctx: Ctx, private readonly prefix: string) {
    this.owner = prefix;
    const p = this.parts;
    p.family = el(`<div class="fx-tc-row"><select class="fx-select fx-char-family" data-automation-id="${prefix}.family"></select></div>`);
    this.family = q<HTMLSelectElement>(p.family, 'select');
    enhanceSelect(this.family, { search: 'Search fonts' }).addEventListener('cv-dd-open', () => void this.loadFonts());
    this.family.addEventListener('change', () => this.set({ font: this.family.value, style: this.stylesOf(this.family.value)[0] ?? 'Regular' }));
    p.style = el(`<div class="fx-tc-row fx-tc-pair"><select class="fx-select" data-automation-id="${prefix}.style"></select><button type="button" class="fx-tc-ot" data-automation-id="${prefix}.opentype" title="OpenType features">OpenType ${icon('chevronDown', 12)}</button></div>`);
    this.style = q<HTMLSelectElement>(p.style, 'select');
    enhanceSelect(this.style).addEventListener('cv-dd-open', () => void this.loadFonts());
    this.style.addEventListener('change', () => this.set({ style: this.style.value }));
    q(p.style, '.fx-tc-ot').addEventListener('click', (e) => void this.openType(e.currentTarget as HTMLElement));
    const grid = (cells: string): HTMLElement => el(`<div class="fx-char-grid">${cells}</div>`);
    const lab = (key: string, title: string, glyph: string): string => `<span class="fx-char-l" title="${title}">${glyph}</span><span data-s="${key}"></span>`;
    p.size = grid(lab('size', 'Font size', icon('iText', 13)) + lab('leading', 'Leading', icon('leading', 13)));
    p.kern = grid(`<span class="fx-char-l" title="Kerning">V/A</span><span data-s="kerning"><select class="fx-select" data-automation-id="${prefix}.kerning"><option value="metrics">Metrics</option><option value="0">0</option></select></span>${lab('tracking', 'Tracking', 'VA')}`);
    this.kerning = q<HTMLSelectElement>(p.kern, 'select');
    enhanceSelect(this.kerning);
    this.kerning.addEventListener('change', () => this.set({ kerning: this.kerning.value }));
    p.strokeRow = grid(`${lab('strokeWidth', 'Stroke width', icon('vPen', 13))}<span class="fx-char-l" title="Stroke order">${icon('layers', 13)}</span><span data-s="order"><select class="fx-select" data-automation-id="${prefix}.strokeOrder"><option value="fill">Fill Over Stroke</option><option value="stroke">Stroke Over Fill</option></select></span>`);
    this.order = q<HTMLSelectElement>(p.strokeRow, 'select');
    enhanceSelect(this.order);
    this.order.addEventListener('change', () => this.set({ strokeOverFill: this.order.value === 'stroke' }));
    p.scale = grid(lab('vScale', 'Vertical scale', '&#8597;T') + lab('hScale', 'Horizontal scale', '&#8596;T'));
    p.shift = grid(lab('baselineShift', 'Baseline shift', 'A&#8593;') + lab('tsume', 'Tsume', 'Ts'));
    p.join = el(`<div class="fx-tc-seg" role="group" aria-label="Line join">${['miter', 'round', 'bevel'].map((j) => `<button type="button" data-join="${j}" aria-pressed="false" data-automation-id="${prefix}.join.${j}">${j[0].toUpperCase()}${j.slice(1)}</button>`).join('')}</div>`);
    for (const b of Array.from(p.join.querySelectorAll<HTMLElement>('[data-join]'))) b.addEventListener('click', () => this.set({ lineJoin: b.dataset.join }));
    p.paint = el(`<div class="fx-tc-paint">
      <label class="fx-tc-on"><input type="checkbox" data-automation-id="${prefix}.applyFill"><span data-s="fill"></span><button type="button" class="fx-tc-pick" data-pick="fill" title="Pick a fill color from the screen">${icon('eyeDropper', 13)}</button><span>Fill</span></label>
      <label class="fx-tc-on"><input type="checkbox" data-automation-id="${prefix}.applyStroke"><span data-s="strokeColor"></span><button type="button" class="fx-tc-pick" data-pick="stroke" title="Pick a stroke color from the screen">${icon('eyeDropper', 13)}</button><span>Stroke</span></label>
    </div>`);
    [this.applyFill, this.applyStroke] = Array.from(p.paint.querySelectorAll<HTMLInputElement>('input[type="checkbox"]'));
    this.applyFill.addEventListener('change', () => this.set({ applyFill: this.applyFill.checked }));
    this.applyStroke.addEventListener('change', () => this.set({ applyStroke: this.applyStroke.checked }));
    this.fill = new Swatch('#ffffff', (rgb, live) => this.set({ fill: rgb, applyFill: true }, live), `${prefix}.fill`);
    this.strokeColor = new Swatch('#000000', (rgb, live) => this.set({ stroke: rgb, applyStroke: true }, live), `${prefix}.stroke`);
    q(p.paint, '[data-s="fill"]').appendChild(this.fill.el);
    q(p.paint, '[data-s="strokeColor"]').appendChild(this.strokeColor.el);
    const dropper = 'EyeDropper' in window;
    for (const b of Array.from(p.paint.querySelectorAll<HTMLButtonElement>('[data-pick]'))) {
      b.hidden = !dropper;
      b.addEventListener('click', (e) => { e.preventDefault(); void this.pick(b.dataset.pick === 'fill' ? 'fill' : 'stroke'); });
    }
    p.styles = el(`<div class="fx-tc-styles">${STYLE_BUTTONS.map(([k, title, glyph]) => `<button type="button" class="fx-tc-st" data-st="${k}" aria-pressed="false" title="${title}" aria-label="${title}" data-automation-id="${prefix}.${k}">${glyph}</button>`).join('')}</div>`);
    for (const b of Array.from(p.styles.querySelectorAll<HTMLElement>('[data-st]'))) {
      b.addEventListener('click', () => {
        const on = b.getAttribute('aria-pressed') !== 'true', k = b.dataset.st as string;
        this.set(k === 'superscript' || k === 'subscript' ? { baseline: on ? k : 'normal' } : { [k]: on });
      });
    }
    p.ligatures = el(`<label class="fx-tc-check"><input type="checkbox" data-automation-id="${prefix}.ligatures"><span>Ligatures</span></label>`);
    this.ligatures = q<HTMLInputElement>(p.ligatures, 'input');
    this.ligatures.addEventListener('change', () => this.set({ ligatures: this.ligatures.checked }));
    const mk = (key: string, step: number, decimals: number, suffix: string, extra: Partial<ConstructorParameters<typeof Scrub>[0]> = {}): void => {
      const s = new Scrub({ value: 0, step, decimals, suffix, onChange: (v, live) => this.set(key === 'leading' && v < 0 ? { leading: 'auto' } : { [key]: v }, live), onEnd: () => this.end(), id: `${prefix}.${key}`, ...extra });
      for (const h of Object.values(this.parts)) h.querySelector(`[data-s="${key}"]`)?.appendChild(s.el);
      this.scrubs[key] = s;
    };
    mk('size', 0.5, 1, ' px', { min: 0.1 });
    mk('leading', 0.5, 1, ' px', { format: (v) => (v < 0 ? 'Auto' : `${v.toFixed(1)} px`), parse: (s) => (/^\s*auto\s*$/i.test(s) ? -1 : Number.parseFloat(s)) });
    mk('tracking', 1, 0, '');
    mk('strokeWidth', 0.25, 1, ' px', { min: 0 });
    mk('vScale', 1, 0, ' %', { min: 1 });
    mk('hScale', 1, 0, ' %', { min: 1 });
    mk('baselineShift', 0.5, 1, ' px');
    mk('tsume', 1, 0, ' %', { min: 0, max: 100 });
  }

  current(): Doc | null {
    return this.doc;
  }

  target(): LayerRow | undefined {
    return this.ctx.store.state?.layers.find((l) => l.selected && l.type === 'Text');
  }

  private set(params: Record<string, unknown>, live = false): void {
    const l = this.target();
    if (!l && !this.ctx.store.state?.textEdit) return;
    if (live && !this.merge) this.merge = `${this.prefix}-${Date.now()}`;
    const p: Record<string, unknown> = { ...params };
    if (l) p.layer = l.id;
    if (this.merge) p.merge = this.merge;
    void this.ctx.run('layer.setText', p, true);
    if (!live) this.merge = null;
  }

  private end(): void {
    this.merge = null;
    this.ctx.endGesture();
  }

  private async pick(which: 'fill' | 'stroke'): Promise<void> {
    const Dropper = (window as unknown as { EyeDropper?: new () => { open: () => Promise<{ sRGBHex: string }> } }).EyeDropper;
    if (!Dropper) return;
    const r = await new Dropper().open().catch(() => null);
    if (!r) return;
    const h = r.sRGBHex.replace('#', '');
    const rgb = [0, 2, 4].map((i) => Number.parseInt(h.slice(i, i + 2), 16) / 255);
    this.set(which === 'fill' ? { fill: rgb, applyFill: true } : { stroke: rgb, applyStroke: true });
  }

  private stylesOf(family: string): string[] {
    return this.fonts.find((f) => f.family === family)?.styles ?? [];
  }

  private async loadFonts(): Promise<void> {
    if (this.fontsState !== 'none') return;
    this.fontsState = 'asking';
    const r = await Promise.resolve(this.ctx.run<Family[] | { families?: Family[] }>('text.fonts', {}, true)).catch(() => undefined);
    if (!r) { this.fontsState = 'none'; return; }
    this.fontsState = 'done';
    this.fonts = (Array.isArray(r) ? r : r.families ?? []).filter((f) => typeof f.family === 'string' && f.family.length > 0);
    this.fillFamilies();
    this.fillStyles();
  }

  private fillFamilies(): void {
    const cur = this.family.value, names = this.fonts.map((f) => f.family);
    const list = cur && !names.includes(cur) ? [cur, ...names] : names;
    if (list.length === this.family.options.length && list.every((n, i) => this.family.options[i]?.value === n)) return;
    this.family.replaceChildren(...list.map((f) => Object.assign(document.createElement('option'), { value: f, textContent: f })));
    if (cur) this.family.value = cur;
  }

  private fillStyles(): void {
    const cur = String(this.doc?.style ?? this.style.value ?? '');
    const styles = this.stylesOf(this.family.value);
    const list = cur && !styles.includes(cur) ? [cur, ...styles] : styles.length ? styles : [cur || 'Regular'];
    if (list.length === this.style.options.length && list.every((n, i) => this.style.options[i]?.value === n)) { if (cur && this.style.value !== cur) this.style.value = cur; return; }
    this.style.replaceChildren(...list.map((f) => Object.assign(document.createElement('option'), { value: f, textContent: f })));
    if (cur) this.style.value = cur;
  }

  private async openType(anchor: HTMLElement): Promise<void> {
    const l = this.target();
    type Feat = { options?: Record<string, unknown> };
    const info = l ? await Promise.resolve(this.ctx.run<Feat>('text.fontFeatures', { layer: l.id }, true)).catch(() => undefined) : undefined;
    const has = info?.options ?? {};
    const feats = Array.isArray(this.doc?.features) ? (this.doc?.features as string[]) : [];
    const on = (tag: string): boolean => feats.includes(tag);
    const items: PopupEntry[] = OPENTYPE.map(([key, tag, label]) => ({ label, checked: on(tag), enabled: has[key] === true, run: () => this.set({ [key]: !on(tag) }) }));
    items.push('-', { label: 'Oldstyle Figures', checked: on('onum'), enabled: has.oldStyle === true, run: () => this.set({ figureStyle: on('onum') ? 'default' : 'oldStyle' }) });
    items.push({ label: 'Lining Figures', checked: on('lnum'), enabled: has.lining === true, run: () => this.set({ figureStyle: on('lnum') ? 'default' : 'lining' }) });
    const r = anchor.getBoundingClientRect();
    contextMenu(r.left, r.bottom + 2, items);
  }

  sync(st: UiState): boolean {
    const l = this.target();
    if (!l) return false;
    if (this.fontsState === 'none') void this.loadFonts();
    const d = textDocOf(st, l.id);
    if (!d) {
      this.ctx.store.wantTrees(this.owner, [l.id]);
      return true;
    }
    this.doc = d;
    if (document.activeElement !== this.family) {
      const font = String(d.font ?? '');
      if (font && !Array.from(this.family.options).some((o) => o.value === font)) this.family.appendChild(Object.assign(document.createElement('option'), { value: font, textContent: font }));
      if (this.family.value !== font) this.family.value = font;
    }
    this.fillStyles();
    const num = (k: string, dflt: number): number => (typeof d[k] === 'number' ? (d[k] as number) : dflt);
    this.scrubs.size?.set(num('size', 0));
    this.scrubs.leading?.set(d.leadingAuto === true ? -1 : num('leading', num('size', 0) * 1.2));
    this.scrubs.tracking?.set(num('tracking', 0));
    this.scrubs.strokeWidth?.set(num('strokeWidth', 0));
    this.scrubs.vScale?.set(num('vScale', 100));
    this.scrubs.hScale?.set(num('hScale', 100));
    this.scrubs.baselineShift?.set(num('baselineShift', 0));
    this.scrubs.tsume?.set(num('tsume', 0));
    const kern = ['0', 'none', 'off'].includes(String(d.kerning ?? 'metrics')) ? '0' : 'metrics';
    if (this.kerning.value !== kern) this.kerning.value = kern;
    const order = d.strokeOverFill === false ? 'fill' : 'stroke';
    if (this.order.value !== order) this.order.value = order;
    this.fill.set(d.fill);
    this.strokeColor.set(d.stroke);
    if (this.applyFill.checked !== (d.applyFill !== false)) this.applyFill.checked = d.applyFill !== false;
    if (this.applyStroke.checked !== (d.applyStroke === true)) this.applyStroke.checked = d.applyStroke === true;
    if (this.ligatures.checked !== (d.ligatures !== false)) this.ligatures.checked = d.ligatures !== false;
    const join = String(d.lineJoin ?? 'round');
    for (const b of Array.from(this.parts.join.querySelectorAll<HTMLElement>('[data-join]'))) {
      const v = String(b.dataset.join === join);
      if (b.getAttribute('aria-pressed') !== v) b.setAttribute('aria-pressed', v);
    }
    for (const b of Array.from(this.parts.styles.querySelectorAll<HTMLElement>('[data-st]'))) {
      const k = b.dataset.st as string;
      const v = String(k === 'superscript' || k === 'subscript' ? d.baseline === k : d[k] === true);
      if (b.getAttribute('aria-pressed') !== v) b.setAttribute('aria-pressed', v);
    }
    return true;
  }

  setInactive(root: HTMLElement, on: boolean): void {
    setClass(root, 'is-inactive', on);
  }
}
