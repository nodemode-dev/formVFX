import type { Ctx } from '../app/ctx';
import type { UiState } from '../engine/types';
import type { Panel } from '../ui/dock';
import { el, patchList, q, setClass, setDisabled, setHidden, setText, setTitle, swapMedia } from '../ui/dom';
import { commandForm } from '../ui/forms';

const SVG = 'http://www.w3.org/2000/svg';
const NODE_W = 168;
const NODE_H = 52;
const COL = 208;
const ROW = 72;

interface GraphNode {
  uid: number;
  name: string;
  effect: string;
  enabled: boolean;
  takesSecondInput: boolean;
  inputs?: number;
  bound?: Array<{ param: string; name: string; type: string }>;
}

const portY = (inputs: number, k: number): number => (inputs > 2 ? 0.2 + 0.2 * k : k === 1 ? 0.75 : 0.3);

interface Graph {
  uid: number;
  name: string;
  nodes: GraphNode[];
  links: Array<{ from: number; to: number; input: number }>;
  output: number;
  exposed: Array<{ node: number; param: string; name: string }>;
}

interface LibRow {
  name: string;
  description: string;
  source: string;
  params: string[];
}

interface Placed {
  node: GraphNode;
  x: number;
  y: number;
}

export class RecipeEditorPanel implements Panel {
  readonly id = 'recipeEditor';
  readonly title = 'Recipe Editor';
  readonly el: HTMLElement;
  private readonly nodesEl: HTMLElement;
  private readonly edgesEl: SVGSVGElement;
  private readonly pick: HTMLSelectElement;
  private readonly kinds: HTMLSelectElement;
  private readonly note: HTMLElement;
  private readonly preview: HTMLImageElement;
  private readonly libEl: HTMLElement;
  private layer: number | null = null;
  private recipe: number | null = null;
  private graph: Graph | null = null;
  private selected: number | null = null;
  private wiring: number | null = null;
  private library: LibRow[] = [];
  private visible = false;
  private loadSeq = 0;
  private sig = '';

  constructor(private readonly ctx: Ctx) {
    this.el = el(`<div class="fx-rcp">
      <div class="fx-rcp-bar">
        <select class="fx-rcp-pick" data-automation-id="recipeEditor.recipe" title="The selected layer's recipe"></select>
        <select class="fx-rcp-kinds" data-automation-id="recipeEditor.kinds" title="A node to add after the selected node"></select>
        <button class="cv-btn" type="button" data-act="add" data-automation-id="recipeEditor.add">Add Node</button>
        <button class="cv-btn" type="button" data-act="output" data-automation-id="recipeEditor.output">Set Output</button>
        <button class="cv-btn" type="button" data-act="remove" data-automation-id="recipeEditor.remove">Remove Node</button>
        <span class="fx-flex"></span>
        <button class="cv-btn" type="button" data-act="wrap" data-automation-id="recipeEditor.fromEffects" title="Move the layer's effects, in order, into one recipe">Effects to Recipe</button>
        <button class="cv-btn" type="button" data-act="save" data-automation-id="recipeEditor.save" title="Save this recipe to the recipe library">Save to Library</button>
        <button class="cv-btn" type="button" data-act="layer" data-automation-id="recipeEditor.newLayer">New Procedural Layer</button>
      </div>
      <div class="fx-rcp-main">
        <div class="fx-rcp-graph" data-automation-id="recipeEditor.graph"><svg class="fx-rcp-edges" aria-hidden="true"></svg><div class="fx-rcp-nodes"></div><div class="fx-rcp-empty fx-note">Select a layer with a recipe, apply one from the library, or turn the layer's effects into one.</div></div>
        <div class="fx-rcp-side">
          <div class="fx-rcp-prev"><img class="fx-rcp-img" alt="" /></div>
          <input class="fx-rcp-search" type="search" placeholder="Search recipes" data-automation-id="recipeEditor.search" />
          <div class="fx-rcp-lib" data-automation-id="recipeEditor.library"></div>
        </div>
      </div>
      <div class="fx-rcp-note fx-note" data-automation-id="recipeEditor.note"></div>
    </div>`);
    this.nodesEl = q(this.el, '.fx-rcp-nodes');
    this.edgesEl = q<SVGSVGElement>(this.el, '.fx-rcp-edges');
    this.pick = q<HTMLSelectElement>(this.el, '.fx-rcp-pick');
    this.kinds = q<HTMLSelectElement>(this.el, '.fx-rcp-kinds');
    this.note = q(this.el, '.fx-rcp-note');
    this.preview = q<HTMLImageElement>(this.el, '.fx-rcp-img');
    this.libEl = q(this.el, '.fx-rcp-lib');
    this.pick.addEventListener('change', () => {
      this.recipe = Number(this.pick.value) || null;
      this.selected = null;
      void this.load();
    });
    q(this.el, '[data-act="add"]').addEventListener('click', () => void this.add());
    q(this.el, '[data-act="output"]').addEventListener('click', () => void this.edit('proc.set', { output: this.selected }));
    q(this.el, '[data-act="remove"]').addEventListener('click', () => void this.edit('proc.remove', { node: this.selected }).then(() => (this.selected = null)));
    q(this.el, '[data-act="wrap"]').addEventListener('click', () => void this.wrap());
    q(this.el, '[data-act="save"]').addEventListener('click', () => void this.save());
    q(this.el, '[data-act="layer"]').addEventListener('click', () => void this.ctx.run('layer.newProcedural', {}));
    const search = q<HTMLInputElement>(this.el, '.fx-rcp-search');
    search.addEventListener('input', () => this.renderLibrary(search.value));
    this.el.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && this.wiring !== null) {
        this.wiring = null;
        this.paintGraph();
      }
    });
    ctx.store.events.on('state', (st) => this.onState(st));
    ctx.store.events.on('history', () => {
      this.sig = '';
      if (this.visible) void this.load();
    });
  }

  shown(): void {
    this.visible = true;
    void this.loadKinds();
    void this.loadLibrary();
    if (this.ctx.store.state) this.onState(this.ctx.store.state);
  }

  hidden(): void {
    this.visible = false;
  }

  private onState(st: UiState): void {
    if (!this.visible) return;
    const id = st.selection.layers[0] ?? null;
    const row = id ? st.layers.find((l) => l.id === id) : undefined;
    const recipes = (row?.effects ?? []).filter((e) => e.effect === 'fx.recipe').map((e) => ({ uid: e.uid, name: e.name }));
    const sig = `${id}|${recipes.map((r) => `${r.uid}:${r.name}`).join(',')}`;
    if (sig === this.sig) return;
    this.sig = sig;
    this.layer = id;
    if (!recipes.some((r) => r.uid === this.recipe)) this.recipe = recipes[0]?.uid ?? null;
    patchList(this.pick, recipes, {
      key: (r) => String(r.uid),
      create: () => document.createElement('option'),
      update: (o, r) => {
        (o as HTMLOptionElement).value = String(r.uid);
        setText(o, r.name);
      },
    });
    if (this.recipe !== null && this.pick.value !== String(this.recipe)) this.pick.value = String(this.recipe);
    setDisabled(this.pick, recipes.length === 0);
    void this.load();
  }

  private async loadKinds(): Promise<void> {
    if (this.kinds.options.length) return;
    const out = await this.ctx.client.exec<{ nodes: Array<{ id: string; name: string; category: string }> }>('proc.nodeKinds', {}).catch(() => null);
    const rows = (out?.nodes ?? []).slice().sort((a, b) => (a.category === 'Recipe Nodes' ? -1 : b.category === 'Recipe Nodes' ? 1 : a.category.localeCompare(b.category) || a.name.localeCompare(b.name)));
    let group: HTMLOptGroupElement | null = null;
    for (const r of rows) {
      if (!group || group.label !== r.category) {
        group = document.createElement('optgroup');
        group.label = r.category;
        this.kinds.appendChild(group);
      }
      group.appendChild(Object.assign(document.createElement('option'), { value: r.id, textContent: r.name }));
    }
  }

  private async loadLibrary(): Promise<void> {
    const out = await this.ctx.client.exec<{ recipes: LibRow[] }>('recipe.list', {}).catch(() => null);
    this.library = out?.recipes ?? [];
    this.renderLibrary(q<HTMLInputElement>(this.el, '.fx-rcp-search').value);
  }

  private renderLibrary(filter: string): void {
    const f = filter.trim().toLowerCase();
    const rows = this.library.filter((r) => !f || `${r.name} ${r.description}`.toLowerCase().includes(f));
    patchList(this.libEl, rows, {
      key: (r) => `${r.source}:${r.name}`,
      create: (r) => {
        const n = el('<div class="fx-rcp-libitem"><div class="fx-rcp-libhead"><span class="fx-rcp-libname"></span><button class="cv-btn" type="button">Apply</button></div><div class="fx-rcp-libdesc fx-note"></div></div>');
        q(n, 'button').addEventListener('click', () => {
          if (!this.layer) {
            setText(this.note, 'Select a layer to apply the recipe to, or make a New Procedural Layer.');
            return;
          }
          void this.ctx.run('recipe.apply', { recipe: r.name, layer: this.layer });
        });
        return n;
      },
      update: (n, r) => {
        setText(q(n, '.fx-rcp-libname'), r.name);
        setText(q(n, '.fx-rcp-libdesc'), r.description);
        setTitle(n, r.params.length ? `Parameters: ${r.params.join(', ')}` : r.description);
      },
    });
  }

  private async load(): Promise<void> {
    const seq = ++this.loadSeq;
    if (!this.layer || this.recipe === null) {
      this.graph = null;
      this.paintGraph();
      return;
    }
    const g = await this.ctx.client.exec<Graph>('proc.graph', { layer: this.layer, recipe: this.recipe }).catch(() => null);
    if (seq !== this.loadSeq) return;
    this.graph = g;
    if (g && this.selected !== null && !g.nodes.some((n) => n.uid === this.selected)) this.selected = null;
    this.paintGraph();
    void this.refreshPreview();
  }

  private place(g: Graph): Placed[] {
    const depth = new Map<number, number>();
    const visit = (uid: number, seen: Set<number>): number => {
      if (depth.has(uid)) return depth.get(uid) ?? 0;
      if (seen.has(uid)) return 0;
      seen.add(uid);
      const ins = g.links.filter((l) => l.to === uid).map((l) => visit(l.from, seen) + 1);
      const d = ins.length ? Math.max(...ins) : 0;
      depth.set(uid, d);
      return d;
    };
    for (const n of g.nodes) visit(n.uid, new Set());
    const rows = new Map<number, number>();
    return g.nodes.map((node) => {
      const d = depth.get(node.uid) ?? 0;
      const r = rows.get(d) ?? 0;
      rows.set(d, r + 1);
      return { node, x: 16 + d * COL, y: 16 + r * ROW };
    });
  }

  private paintGraph(): void {
    const g = this.graph;
    const placed = g ? this.place(g) : [];
    setHidden(q(this.el, '.fx-rcp-empty'), !!g && g.nodes.length > 0);
    const at = new Map(placed.map((p) => [p.node.uid, p]));
    patchList(this.nodesEl, placed, {
      key: (p) => String(p.node.uid),
      create: (p) => {
        const n = el(`<div class="fx-rcp-node"><span class="fx-rcp-port fx-rcp-in" data-input="0" data-type="image" title="Image in"></span><span class="fx-rcp-port fx-rcp-in" data-input="1" data-type="image" title="Second image in (iChannel1)"></span><span class="fx-rcp-port fx-rcp-in" data-input="2" data-type="image" title="Image in (iChannel2)"></span><span class="fx-rcp-port fx-rcp-in" data-input="3" data-type="image" title="Image in (iChannel3)"></span><span class="fx-rcp-nname"></span><span class="fx-rcp-nfx"></span><span class="fx-rcp-binds"></span><span class="fx-rcp-port fx-rcp-out" data-type="image" title="Image out: click, then click an input"></span></div>`);
        n.addEventListener('click', (e) => {
          const t = e.target as HTMLElement;
          const uid = p.node.uid;
          const input = t.classList.contains('fx-rcp-in') ? Number(t.dataset.input ?? '0') : -1;
          if (t.classList.contains('fx-rcp-out')) {
            this.wiring = this.wiring === uid ? null : uid;
          } else if (input >= 0 && this.wiring !== null) {
            const from = this.wiring;
            this.wiring = null;
            void this.edit('proc.connect', { from, to: uid, input });
          } else if (input >= 0 && e.shiftKey) {
            void this.edit('proc.disconnect', { to: uid, input });
          } else {
            this.selected = uid;
            void this.refreshPreview();
          }
          this.paintGraph();
        });
        return n;
      },
      update: (n, p) => {
        n.style.transform = `translate(${p.x}px, ${p.y}px)`;
        setText(q(n, '.fx-rcp-nname'), p.node.name);
        setText(q(n, '.fx-rcp-nfx'), p.node.effect);
        const inputs = p.node.inputs ?? (p.node.takesSecondInput ? 2 : 1);
        for (const port of Array.from(n.querySelectorAll<HTMLElement>('.fx-rcp-in'))) {
          const k = Number(port.dataset.input ?? '0');
          setHidden(port, k >= inputs);
          const top = `calc(${Math.round(portY(inputs, k) * 100)}% - 5px)`;
          if (port.style.top !== top) port.style.top = top;
        }
        const bound = p.node.bound ?? [];
        const binds = q(n, '.fx-rcp-binds');
        const sig = bound.map((b) => `${b.param}:${b.type}`).join(',');
        if (binds.dataset.sig !== sig) {
          binds.dataset.sig = sig;
          binds.replaceChildren(...bound.map((b) => {
            const s = el('<span class="fx-rcp-sock"></span>');
            s.dataset.type = b.type;
            s.title = `${b.name}: driven by a ${b.type} value graph`;
            return s;
          }));
        }
        setHidden(binds, bound.length === 0);
        setClass(n, 'is-selected', p.node.uid === this.selected);
        setClass(n, 'is-output', !!g && p.node.uid === (g.output || g.nodes[g.nodes.length - 1]?.uid));
        setClass(n, 'is-off', !p.node.enabled);
        setClass(n, 'is-wiring', p.node.uid === this.wiring);
      },
    });
    const edges = (g?.links ?? []).filter((l) => at.has(l.from) && at.has(l.to));
    const have = new Map<string, SVGPathElement>();
    for (const c of Array.from(this.edgesEl.children) as SVGPathElement[]) have.set(c.dataset.key ?? '', c);
    const keep = new Set<string>();
    for (const l of edges) {
      const k = `${l.from}-${l.to}-${l.input}`;
      keep.add(k);
      let path = have.get(k);
      if (!path) {
        path = document.createElementNS(SVG, 'path');
        path.dataset.key = k;
        path.setAttribute('class', 'fx-rcp-edge');
        this.edgesEl.appendChild(path);
      }
      const a = at.get(l.from);
      const b = at.get(l.to);
      if (!a || !b) continue;
      const x1 = a.x + NODE_W;
      const y1 = a.y + NODE_H / 2;
      const x2 = b.x;
      const y2 = b.y + NODE_H * portY(b.node.inputs ?? (b.node.takesSecondInput ? 2 : 1), l.input);
      const d = `M${x1},${y1} C${x1 + 60},${y1} ${x2 - 60},${y2} ${x2},${y2}`;
      if (path.getAttribute('d') !== d) path.setAttribute('d', d);
    }
    for (const [k, p] of have) if (!keep.has(k)) p.remove();
    const w = Math.max(...placed.map((p) => p.x + NODE_W + 24), 0);
    const h = Math.max(...placed.map((p) => p.y + NODE_H + 24), 0);
    this.edgesEl.setAttribute('width', String(w));
    this.edgesEl.setAttribute('height', String(h));
    const sel = this.selected !== null;
    setDisabled(q<HTMLButtonElement>(this.el, '[data-act="output"]'), !sel);
    setDisabled(q<HTMLButtonElement>(this.el, '[data-act="remove"]'), !sel);
    setDisabled(q<HTMLButtonElement>(this.el, '[data-act="add"]'), !g);
    setDisabled(q<HTMLButtonElement>(this.el, '[data-act="save"]'), !this.layer);
    setDisabled(q<HTMLButtonElement>(this.el, '[data-act="wrap"]'), !this.layer);
    setText(this.note, this.wiring !== null ? 'Click an input on the left of a node to connect; Esc cancels.' : g ? `${g.nodes.length} ${g.nodes.length === 1 ? 'node' : 'nodes'} · ${g.exposed.length} exposed ${g.exposed.length === 1 ? 'parameter' : 'parameters'} · edit node values in Effect Controls; Shift-click an input to disconnect it` : '');
  }

  private async refreshPreview(): Promise<void> {
    if (!this.layer || this.recipe === null || !this.graph) return;
    const out = await this.ctx.client.exec<{ png: string; shaderError?: string | null }>('proc.preview', { layer: this.layer, recipe: this.recipe, node: this.selected ?? undefined, maxSide: 224 }).catch(() => null);
    if (!out) return;
    await swapMedia(this.preview, `data:image/png;base64,${out.png}`).catch(() => undefined);
    if (out.shaderError) setText(this.note, `Shader: ${out.shaderError}`);
  }

  private async edit(command: string, params: Record<string, unknown>): Promise<void> {
    if (!this.layer || this.recipe === null) return;
    await this.ctx.run(command, { layer: this.layer, recipe: this.recipe, ...params });
  }

  private async add(): Promise<void> {
    const effect = this.kinds.value;
    if (!effect) return;
    const p: Record<string, unknown> = { effect };
    if (this.selected !== null) p.from = this.selected;
    await this.edit('proc.add', p);
  }

  private async wrap(): Promise<void> {
    if (!this.layer) return;
    await this.ctx.run('recipe.fromSelection', { layer: this.layer });
  }

  private async save(): Promise<void> {
    if (!this.layer) return;
    const spec = this.ctx.specs.get('recipe.save');
    if (!spec) return;
    const form = await commandForm(spec, { layer: this.layer, recipe: this.recipe ?? undefined, name: this.graph?.name ?? 'My Recipe', overwrite: true });
    if (!form) return;
    const out = await this.ctx.run<{ path: string }>('recipe.save', form.params);
    if (out?.path) {
      setText(this.note, `Saved to ${out.path}`);
      void this.loadLibrary();
    }
  }
}
