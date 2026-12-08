import type { Ctx } from '../app/ctx';
import type { GroupNode, LayerRow, PropNode, UiState } from '../engine/types';
import type { Panel } from '../ui/dock';
import { el, q, setClass, setText } from '../ui/dom';
import { icon } from '../ui/icons';
import { fontAxisEntry } from '../ui/layer-menu';
import { contextMenu, type PopupEntry } from '../ui/popup';
import { PropEditor } from '../ui/prop-editor';
import { TextControls } from '../ui/text-controls';

type Node = PropNode | GroupNode;
type Row = { el: HTMLElement; editor: PropEditor; sw: HTMLElement; node: PropNode };

const SECTIONS: Array<[string, string]> = [
  ['transform', 'Layer Transform'],
  ['geometry', 'Geometry Options'],
  ['material', 'Material Options'],
  ['text', 'Text'],
  ['paragraph', 'Paragraph'],
  ['animation', 'Text Animation'],
];

const PRESET_NAMES: Record<string, string> = {
  typewriter: 'Typewriter',
  fadeUpCharacters: 'Fade Up Characters',
  bounceInWords: 'Bounce In Words',
  trackingIn: 'Tracking In',
  scramble: 'Scramble',
  blurIn: 'Blur In',
  jitter: 'Jitter',
  dropInLines: 'Drop In Lines',
};

function group(tree: { children: Node[] } | undefined, match: string): GroupNode | undefined {
  return tree?.children.find((c): c is GroupNode => c.k === 'g' && c.match === match);
}

/** One panel for the selected layer (0.63.0): its transform, Geometry and Material Options on 3D text and shape layers,
 *  and for text layers the Character controls, Paragraph and Text Animation. Sections show or hide with the layer;
 *  rows are kept per property and only rebuilt when the property list itself changes. */
export class PropertiesPanel implements Panel {
  readonly id = 'properties';
  readonly title = 'Properties';
  readonly el: HTMLElement;
  private readonly sec: Record<string, HTMLElement> = {};
  private readonly rows: Record<string, Map<number, Row>> = {};
  private readonly tc: TextControls;
  private readonly empty: HTMLElement;
  private readonly title3d: HTMLElement;
  private layerId: number | null = null;

  constructor(private readonly ctx: Ctx) {
    this.el = el(`<div class="fx-props" data-automation-id="properties.root">
      <div class="fx-props-empty" data-automation-id="properties.empty">Select a layer to see its properties.</div>
      <div class="fx-props-layer"><span class="fx-props-name"></span></div>
    </div>`);
    this.empty = q(this.el, '.fx-props-empty');
    this.title3d = q(this.el, '.fx-props-name');
    for (const [key, label] of SECTIONS) {
      const s = el(`<section class="fx-props-sec" data-sec="${key}" data-automation-id="properties.${key}" hidden>
        <header class="fx-props-head"><button type="button" class="fx-props-twirl" aria-expanded="true">${icon('chevronDown', 12)}<span class="fx-props-label"></span></button><span class="fx-flex"></span></header>
        <div class="fx-props-body"></div>
      </section>`);
      setText(q(s, '.fx-props-label'), label);
      const tw = q(s, '.fx-props-twirl');
      tw.addEventListener('click', () => {
        const open = tw.getAttribute('aria-expanded') !== 'true';
        tw.setAttribute('aria-expanded', String(open));
        q(s, '.fx-props-body').hidden = !open;
      });
      this.sec[key] = s;
      this.rows[key] = new Map();
      this.el.appendChild(s);
    }
    const reset = el('<button type="button" class="fx-link" data-automation-id="properties.transform.reset" title="Put every transform property back to its default">Reset</button>');
    reset.addEventListener('click', () => this.resetTransform());
    q(this.sec.transform, '.fx-props-head').appendChild(reset);
    const renderer = el('<div class="fx-props-note" data-role="renderer" hidden><span>Geometry Options extrude this layer in the Advanced 3D renderer.</span><button type="button" class="fx-link" data-automation-id="properties.useAdvanced3d">Use Advanced 3D</button></div>');
    q(renderer, 'button').addEventListener('click', () => void this.ctx.run('comp.renderer', { renderer: 'advanced3d' }));
    q(this.sec.geometry, '.fx-props-body').before(renderer);
    this.tc = new TextControls(ctx, 'properties.text');
    const p = this.tc.parts;
    const textBody = q(this.sec.text, '.fx-props-body');
    textBody.append(p.family, p.style, p.size, p.kern, p.paint);
    textBody.appendChild(this.more('text', [p.strokeRow, p.scale, p.shift, p.join, p.styles, p.ligatures]));
    const para = el(`<div class="fx-align-row">${[['left', 'alignLeft', 'Left Align Text'], ['center', 'alignCenter', 'Center Text'], ['right', 'alignRight', 'Right Align Text'], ['justifyLeft', 'alignJustify', 'Justify Last Line Left'], ['justifyAll', 'alignJustify', 'Justify All Lines']].map(([j, ic, t]) => `<button type="button" class="cv-icon-btn" data-j="${j}" title="${t}" aria-label="${t}" aria-pressed="false" data-automation-id="properties.paragraph.${j}">${icon(ic, 16)}</button>`).join('')}</div>`);
    for (const b of Array.from(para.querySelectorAll<HTMLElement>('[data-j]'))) b.addEventListener('click', () => this.text({ justify: b.dataset.j }));
    q(this.sec.paragraph, '.fx-props-body').appendChild(para);
    const anim = el('<div class="fx-props-btns"><button type="button" class="fx-props-btn" data-act="animator" data-automation-id="properties.addAnimator">' + icon('plus', 12) + '<span>Add Animator</span></button><button type="button" class="fx-props-btn" data-act="presets" data-automation-id="properties.presets"><span>Presets</span></button></div>');
    q(anim, '[data-act="animator"]').addEventListener('click', (e) => void this.animatorMenu(e.currentTarget as HTMLElement));
    q(anim, '[data-act="presets"]').addEventListener('click', (e) => void this.presetMenu(e.currentTarget as HTMLElement));
    q(this.sec.animation, '.fx-props-body').appendChild(anim);
    ctx.store.watch((st) => this.sync(st));
  }

  private more(key: string, parts: HTMLElement[]): HTMLElement {
    const box = el(`<div class="fx-props-more"><button type="button" class="fx-props-btn" aria-expanded="false" data-automation-id="properties.${key}.more">${icon('dots', 12)}<span class="fx-props-label">More</span></button><div class="fx-props-extra" hidden></div></div>`);
    const extra = q(box, '.fx-props-extra');
    extra.append(...parts);
    const b = q(box, 'button');
    b.addEventListener('click', () => {
      const open = b.getAttribute('aria-expanded') !== 'true';
      b.setAttribute('aria-expanded', String(open));
      extra.hidden = !open;
      setText(q(b, '.fx-props-label'), open ? 'Less' : 'More');
    });
    return box;
  }

  private layer(): LayerRow | undefined {
    return this.ctx.store.state?.layers.find((l) => l.selected);
  }

  private text(params: Record<string, unknown>): void {
    const l = this.layer();
    if (l) void this.ctx.run('layer.setText', { layer: l.id, ...params });
  }

  private resetTransform(): void {
    const l = this.layer();
    if (!l) return;
    for (const r of this.rows.transform.values()) void this.ctx.run('prop.reset', { layer: l.id, prop: r.node.uid });
  }

  private async animatorMenu(anchor: HTMLElement): Promise<void> {
    const l = this.layer();
    if (!l) return;
    const list = await Promise.resolve(this.ctx.run<Array<{ property: string; label: string }>>('text.animatorProperties', {}, true)).catch(() => undefined);
    const r = anchor.getBoundingClientRect();
    const items: PopupEntry[] = (list ?? []).filter((a) => a.property !== 'fontAxis').map((a) => ({ label: a.label, run: () => void this.ctx.run('layer.addTextAnimator', { layer: l.id, properties: [a.property] }) }));
    contextMenu(r.left, r.bottom + 2, [...items, '-', fontAxisEntry(this.ctx, l.id)]);
  }

  private async presetMenu(anchor: HTMLElement): Promise<void> {
    const l = this.layer();
    if (!l) return;
    const got = await Promise.resolve(this.ctx.run<{ builtin?: string[] }>('text.presets', {}, true)).catch(() => undefined);
    const r = anchor.getBoundingClientRect();
    contextMenu(r.left, r.bottom + 2, (got?.builtin ?? []).map((id) => ({ label: PRESET_NAMES[id] ?? id, run: () => void this.ctx.run('layer.applyTextPreset', { layer: l.id, preset: id }) })));
  }

  private show(key: string, on: boolean): void {
    if (this.sec[key].hidden === on) this.sec[key].hidden = !on;
  }

  private fill(key: string, l: LayerRow, g: GroupNode | undefined): void {
    const body = q(this.sec[key], '.fx-props-body');
    const props = (g?.children ?? []).filter((c): c is PropNode => c.k === 'p');
    const rows = this.rows[key];
    const same = props.length === rows.size && props.every((p) => rows.get(p.uid)?.editor.matches(p));
    if (!same) {
      const next = new Map<number, Row>();
      const els: HTMLElement[] = [];
      for (const p of props) {
        const old = rows.get(p.uid);
        const row = old && old.editor.matches(p) ? old : this.row(l, p);
        next.set(p.uid, row);
        els.push(row.el);
      }
      rows.clear();
      for (const [k, v] of next) rows.set(k, v);
      const cur = Array.from(body.children);
      if (cur.length !== els.length || cur.some((c, i) => c !== els[i])) body.replaceChildren(...els);
    }
    for (const p of props) {
      const r = rows.get(p.uid);
      if (!r) continue;
      r.node = p;
      r.editor.update(p);
      setClass(r.sw, 'is-on', p.animated);
      if (r.sw.getAttribute('aria-pressed') !== String(p.animated)) r.sw.setAttribute('aria-pressed', String(p.animated));
    }
  }

  private row(l: LayerRow, p: PropNode): Row {
    const n = el(`<div class="fx-props-row" data-automation-id="properties.prop.${p.uid}"><button type="button" class="fx-stopwatch" title="Stopwatch: animate this property over time" aria-label="Animate this property over time" aria-pressed="false">${icon('stopwatch', 13)}</button><span class="fx-props-pname"></span><span class="fx-props-val"></span></div>`);
    setText(q(n, '.fx-props-pname'), p.name);
    const editor = new PropEditor(this.ctx, l, p, () => this.ctx.store.state?.layers ?? []);
    q(n, '.fx-props-val').appendChild(editor.el);
    const sw = q(n, '.fx-stopwatch');
    const r: Row = { el: n, editor, sw, node: p };
    sw.addEventListener('click', () => void this.ctx.run('prop.toggleAnimation', { layer: l.id, prop: r.node.uid }));
    n.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      contextMenu(e.clientX, e.clientY, [{ label: 'Reset', run: () => void this.ctx.run('prop.reset', { layer: l.id, prop: r.node.uid }) }]);
    });
    return r;
  }

  private sync(st: UiState): void {
    const l = this.layer();
    if (this.empty.hidden === !l) this.empty.hidden = !!l;
    if (!l) {
      for (const [key] of SECTIONS) this.show(key, false);
      setText(this.title3d, '');
      this.layerId = null;
      return;
    }
    if (this.layerId !== l.id) {
      for (const m of Object.values(this.rows)) m.clear();
      for (const [key] of SECTIONS) q(this.sec[key], '.fx-props-body').hidden = q(this.sec[key], '.fx-props-twirl').getAttribute('aria-expanded') !== 'true';
      this.layerId = l.id;
    }
    setText(this.title3d, `${l.index}. ${l.name}`);
    const tree = st.trees[String(l.id)] as unknown as { children: Node[] } | undefined;
    if (!tree) {
      this.ctx.store.wantTrees('properties', [l.id]);
      return;
    }
    const solid3d = l.is3d && (l.type === 'Text' || l.type === 'Shape');
    this.show('transform', true);
    this.fill('transform', l, group(tree, 'transform'));
    const geo = solid3d ? group(tree, 'geometryOptions') : undefined;
    this.show('geometry', !!geo);
    if (geo) this.fill('geometry', l, geo);
    const note = q(this.sec.geometry, '[data-role="renderer"]');
    const needs = !!geo && st.comp?.renderer?.toLowerCase() !== 'advanced3d';
    if (note.hidden === needs) note.hidden = !needs;
    const mat = l.is3d ? group(tree, 'materialOptions') : undefined;
    this.show('material', !!mat);
    if (mat) this.fill('material', l, mat);
    const isText = l.type === 'Text';
    for (const key of ['text', 'paragraph', 'animation']) this.show(key, isText);
    if (isText) {
      this.tc.sync(st);
      const j = String(this.tc.current()?.justify ?? 'Left');
      for (const b of Array.from(this.sec.paragraph.querySelectorAll<HTMLElement>('[data-j]'))) {
        const on = String(b.dataset.j?.toLowerCase() === j.toLowerCase());
        if (b.getAttribute('aria-pressed') !== on) b.setAttribute('aria-pressed', on);
      }
    }
  }
}
