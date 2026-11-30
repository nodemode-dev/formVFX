import type { Ctx } from '../app/ctx';
import { comfy, comfyError, type ComfyJob, type ComfyJobAnswer, type ComfyReadiness, type ComfySlot, type ComfySource, type ComfyWorkflow } from '../engine/comfy';
import type { UiState } from '../engine/types';
import type { Panel } from '../ui/dock';
import { el, escapeHtml, patchList, q, setClass, setDisabled, setHidden, setText, setValue, swapMedia } from '../ui/dom';
import { icon } from '../ui/icons';
import { t } from '../ui/i18n';

const MEDIA = new Set(['image', 'mask', 'frames', 'movie', 'video', 'keyframes', 'media']);
const POLL_MS = 1500;

const tf = (english: string, vars: Record<string, string | number> = {}): string =>
  t(english).replace(/\{(\w+)\}/g, (all, k: string) => (k in vars ? String(vars[k]) : all));

function readinessWords(r: ComfyReadiness): string {
  if (r.ready) return t('Ready to run.');
  const parts: string[] = [];
  const packs = r.packs.filter((p) => !p.present).map((p) => p.name);
  if (packs.length) parts.push(tf("Install these node packs into ComfyUI's custom_nodes: {list}.", { list: packs.join(', ') }));
  const nodes = r.nodes.filter((n) => !n.present).length;
  if (nodes && !packs.length) parts.push(tf('{n} node type(s) are missing on the server.', { n: nodes }));
  for (const m of r.models.filter((x) => !x.present)) {
    const v = { file: m.file, mb: Math.round(m.size_mb), source: m.source, place: m.place };
    parts.push(m.gated ? tf('Missing model {file} ({mb} MB from {source}, accept its terms first); put it in {place}.', v) : tf('Missing model {file} ({mb} MB from {source}); put it in {place}.', v));
  }
  return parts.join(' ') || t('Not ready yet.');
}

const stateWords: Record<ComfyJob['state'], string> = {
  queued: 'Waiting in the queue',
  running: 'Running',
  done: 'Done',
  failed: 'Failed',
  cancelled: 'Cancelled',
};

interface SlotForm {
  root: HTMLElement;
  read: () => Record<string, unknown>;
  media: string[];
  masks: string[];
}

export class ComfyPanel implements Panel {
  readonly id = 'comfy';
  readonly title = 'Generate with Comfy';
  readonly el: HTMLElement;
  private started = false;
  private workflows: ComfyWorkflow[] = [];
  private forms = new Map<string, SlotForm>();
  private job: ComfyJob | null = null;
  private timer = 0;
  private visible = false;
  private readonly address: HTMLInputElement;
  private readonly picker: HTMLSelectElement;
  private readonly slotsHost: HTMLElement;
  private readonly runBtn: HTMLButtonElement;
  private readonly retryBtn: HTMLButtonElement;
  private readonly cancelBtn: HTMLButtonElement;
  private readonly preview: HTMLImageElement;

  constructor(private readonly ctx: Ctx) {
    this.el = el(`<div class="fx-cf">
      <div class="fx-term-bar"><span class="fx-term-title">${icon('cfGenerate', 14)}<span>Generate with Comfy</span></span></div>
      <section class="fx-cf-sec">
        <label class="cv-field"><span>Server address</span>
          <span class="fx-cf-row"><input class="cv-input" type="text" spellcheck="false" placeholder="http://127.0.0.1:8188" data-automation-id="comfy.address"><button class="cv-btn" type="button" data-act="test" data-automation-id="comfy.test">Test</button></span>
        </label>
        <div class="fx-cf-note" data-r="server" data-automation-id="comfy.serverStatus">Not checked yet.</div>
      </section>
      <section class="fx-cf-sec">
        <label class="cv-field"><span>Workflow</span><select class="cv-input" data-automation-id="comfy.workflow"></select></label>
        <div class="fx-cf-note" data-r="about"></div>
        <div class="fx-cf-note" data-r="ready" data-automation-id="comfy.readiness"></div>
        <div class="fx-cf-slots" data-automation-id="comfy.slots"></div>
        <div class="fx-cf-note" data-r="source" data-automation-id="comfy.source"></div>
      </section>
      <section class="fx-cf-sec">
        <div class="fx-cf-actions">
          <button class="cv-btn cv-btn-primary" type="button" data-act="run" data-automation-id="comfy.run">Run</button>
          <button class="cv-btn" type="button" data-act="retry" data-automation-id="comfy.retry" disabled>Retry with another seed</button>
          <span class="fx-flex"></span>
          <button class="cv-btn" type="button" data-act="cancel" data-automation-id="comfy.cancel" disabled>Cancel</button>
        </div>
        <div class="fx-progress-bar"><div class="fx-progress-fill" data-automation-id="comfy.progress"></div></div>
        <div class="fx-cf-note" data-r="status" data-automation-id="comfy.status">No job yet.</div>
        <div class="fx-cf-preview"><img alt="" data-automation-id="comfy.preview" hidden></div>
        <div class="fx-cf-note" data-r="result" data-automation-id="comfy.result"></div>
      </section>
    </div>`);
    this.address = q<HTMLInputElement>(this.el, '[data-automation-id="comfy.address"]');
    this.picker = q<HTMLSelectElement>(this.el, '[data-automation-id="comfy.workflow"]');
    this.slotsHost = q(this.el, '.fx-cf-slots');
    this.runBtn = q<HTMLButtonElement>(this.el, '[data-act="run"]');
    this.retryBtn = q<HTMLButtonElement>(this.el, '[data-act="retry"]');
    this.cancelBtn = q<HTMLButtonElement>(this.el, '[data-act="cancel"]');
    this.preview = q<HTMLImageElement>(this.el, '[data-automation-id="comfy.preview"]');
    q(this.el, '[data-act="test"]').addEventListener('click', () => void this.test(true));
    this.address.addEventListener('keydown', (e) => { if (e.key === 'Enter') void this.test(true); });
    this.picker.addEventListener('change', () => void this.pick());
    this.runBtn.addEventListener('click', () => void this.run());
    this.retryBtn.addEventListener('click', () => void this.retry());
    this.cancelBtn.addEventListener('click', () => void this.cancel());
    setDisabled(this.runBtn, true);
    ctx.store.watch((st) => this.sourceLine(st));
  }

  shown(): void {
    this.visible = true;
    if (this.job && !this.finished(this.job)) this.schedule();
    if (this.started) return;
    this.started = true;
    void this.start();
  }

  hidden(): void {
    this.visible = false;
    window.clearTimeout(this.timer);
  }

  private note(key: string, text: string): void {
    setText(q(this.el, `[data-r="${key}"]`), text);
  }

  private async start(): Promise<void> {
    try {
      const s = await comfy.settings();
      setValue(this.address, s.address);
    } catch (e) {
      this.note('server', comfyError(e));
      return;
    }
    await this.test(false);
  }

  private async test(save: boolean): Promise<void> {
    this.note('server', t('Checking the server...'));
    try {
      if (save) await comfy.saveSettings({ address: this.address.value.trim() });
      const h = await comfy.handshake();
      if (!h.installed) {
        this.note('server', h.message || t("Comfy answers, but Comfy-FormBridge-Suite is not installed. Install it into ComfyUI's custom_nodes and restart the server."));
        this.setWorkflows([]);
        return;
      }
      if (h.supported === false || h.comfyui?.supported === false) {
        this.note('server', h.message || tf('This Comfy server is too old. The pack needs version {v} or later.', { v: h.comfyui?.minimum ?? '?' }));
        this.setWorkflows([]);
        return;
      }
      this.note('server', tf('Connected: Comfy {comfy}, {pack} {version}, {device}.', { comfy: h.comfyui?.version ?? '', pack: h.pack?.name ?? '', version: h.pack?.version ?? '', device: h.device?.name ?? '' }));
      const w = await comfy.workflows();
      this.setWorkflows(w.workflows.filter((x) => x.id !== 'formbridge.selftest'));
    } catch (e) {
      this.note('server', comfyError(e));
      this.setWorkflows([]);
    }
  }

  private setWorkflows(list: ComfyWorkflow[]): void {
    this.workflows = list;
    const keep = this.picker.value;
    patchList(this.picker, list, {
      key: (w) => w.id,
      create: () => document.createElement('option'),
      update: (node, w) => {
        const o = node as HTMLOptionElement;
        if (o.value !== w.id) o.value = w.id;
        setText(o, w.ready === false ? tf('{title} (not ready)', { title: w.title }) : w.title);
      },
    });
    if (list.some((w) => w.id === keep)) this.picker.value = keep;
    void this.pick();
  }

  private current(): ComfyWorkflow | undefined {
    return this.workflows.find((w) => w.id === this.picker.value);
  }

  private async pick(): Promise<void> {
    const w = this.current();
    for (const [id, f] of this.forms) setHidden(f.root, id !== w?.id);
    this.note('about', w ? w.description : '');
    this.note('ready', '');
    this.sourceLine(this.ctx.store.state);
    setDisabled(this.runBtn, !w || this.busy());
    if (!w) return;
    if (!this.forms.has(w.id)) {
      const f = this.buildForm(w);
      this.forms.set(w.id, f);
      this.slotsHost.appendChild(f.root);
    }
    this.note('ready', t('Checking what this workflow needs...'));
    try {
      const r = await comfy.readiness(w.id);
      if (this.current()?.id === w.id) this.note('ready', readinessWords(r));
    } catch (e) {
      if (this.current()?.id === w.id) this.note('ready', comfyError(e));
    }
  }

  private buildForm(w: ComfyWorkflow): SlotForm {
    const root = el(`<div class="fx-cf-form" data-automation-id="comfy.form.${escapeHtml(w.id)}"></div>`);
    const readers: Array<() => [string, unknown] | null> = [];
    const media: string[] = [];
    const masks: string[] = [];
    for (const s of w.slots) {
      if (MEDIA.has(s.type)) { (s.type === 'mask' ? masks : media).push(s.name); continue; }
      const { row, read } = this.slotField(w.id, s);
      root.appendChild(row);
      readers.push(read);
    }
    return {
      root,
      media,
      masks,
      read: () => Object.fromEntries(readers.map((r) => r()).filter((x): x is [string, unknown] => x !== null)),
    };
  }

  private slotField(wid: string, s: ComfySlot): { row: HTMLElement; read: () => [string, unknown] | null } {
    const id = `comfy.slot.${wid}.${s.name}`;
    const label = escapeHtml(s.name.replace(/_/g, ' '));
    const tip = escapeHtml(s.description ?? '');
    const def = s.default;
    if (s.type === 'bool') {
      const row = el(`<label class="cv-field" title="${tip}"><span>${label}</span><input type="checkbox" data-automation-id="${escapeHtml(id)}"></label>`);
      const box = q<HTMLInputElement>(row, 'input');
      box.checked = def === true;
      return { row, read: () => [s.name, box.checked] };
    }
    if (s.type === 'choice') {
      const row = el(`<label class="cv-field" title="${tip}"><span>${label}</span><select class="cv-input" data-automation-id="${escapeHtml(id)}"></select></label>`);
      const sel = q<HTMLSelectElement>(row, 'select');
      for (const c of s.choices ?? []) sel.appendChild(Object.assign(document.createElement('option'), { value: c, textContent: c }));
      if (typeof def === 'string') sel.value = def;
      return { row, read: () => [s.name, sel.value] };
    }
    const numeric = s.type === 'int' || s.type === 'float' || s.type === 'seed';
    const row = el(`<label class="cv-field" title="${tip}"><span>${label}</span><input class="cv-input" type="${numeric ? 'number' : 'text'}" spellcheck="false" data-automation-id="${escapeHtml(id)}"></label>`);
    const inp = q<HTMLInputElement>(row, 'input');
    if (numeric) {
      if (s.min !== undefined) inp.min = String(s.min);
      if (s.max !== undefined) inp.max = String(s.max);
      inp.step = s.step !== undefined ? String(s.step) : s.type === 'float' ? 'any' : '1';
    }
    if (s.type === 'size' && Array.isArray(def)) inp.value = def.join('x');
    else if (s.type === 'points' && Array.isArray(def)) inp.value = (def as number[][]).map((p) => p.join(',')).join(' ');
    else if (def !== undefined && def !== null) inp.value = String(def);
    if (s.type === 'size') inp.placeholder = '1024x576';
    if (s.type === 'points') inp.placeholder = 'x,y x,y';
    return {
      row,
      read: () => {
        const v = inp.value.trim();
        if (!v) return null;
        if (numeric) return Number.isFinite(Number(v)) ? [s.name, Number(v)] : null;
        if (s.type === 'size') {
          const m = v.split(/[x, ]+/).map(Number);
          return m.length === 2 && m.every(Number.isFinite) ? [s.name, m] : null;
        }
        if (s.type === 'points') return [s.name, v.split(/\s+/).map((p) => p.split(',').map(Number)).filter((p) => p.length === 2 && p.every(Number.isFinite))];
        return [s.name, v];
      },
    };
  }

  private source(st: UiState | null, index = 0): { layer: number; comp: number; range: [number, number]; name: string } | null {
    const comp = this.ctx.store.comp;
    const id = st?.selection.layers[index];
    if (!comp || id === undefined) return null;
    const layer = this.ctx.store.layer(id);
    if (!layer) return null;
    const fps = comp.frameRate || 30;
    const range: [number, number] = [Math.round(comp.workArea[0] * fps), Math.max(Math.round(comp.workArea[0] * fps), Math.round(comp.workArea[1] * fps) - 1)];
    return { layer: id, comp: comp.id, range, name: layer.name };
  }

  private sourceLine(st: UiState | null): void {
    const w = this.current();
    const f = w ? this.forms.get(w.id) : undefined;
    if (!w || (f && !f.media.length && !f.masks.length) || (!f && !w.slots.some((s) => MEDIA.has(s.type)))) {
      this.note('source', '');
      return;
    }
    const src = this.source(st);
    let line = src ? tf('Source: {name}, frames {a} to {b} (the work area).', { name: src.name, a: src.range[0], b: src.range[1] }) : t('Select a layer in the Timeline to use as the source.');
    if (f?.masks.length) {
      const m = this.source(st, 1);
      line += ' ' + (m ? tf('Mask: {name}.', { name: m.name }) : t('Select the mask layer as the second selected layer.'));
    }
    this.note('source', line);
  }

  private busy(): boolean {
    return !!this.job && !this.finished(this.job);
  }

  private finished(j: ComfyJob): boolean {
    return j.state === 'done' || j.state === 'failed' || j.state === 'cancelled';
  }

  private async run(): Promise<void> {
    const w = this.current();
    const f = w ? this.forms.get(w.id) : undefined;
    if (!w || !f) return;
    const sources: Record<string, ComfySource> = {};
    const st = this.ctx.store.state;
    if (f.media.length || f.masks.length) {
      const src = this.source(st);
      if (!src) { this.note('status', t('Select a layer in the Timeline to use as the source.')); return; }
      for (const name of f.media) sources[name] = { layer: src.layer, comp: src.comp, range: src.range };
    }
    if (f.masks.length) {
      const m = this.source(st, 1);
      if (!m) { this.note('status', t('Select the mask layer as the second selected layer.')); return; }
      for (const name of f.masks) sources[name] = { layer: m.layer, comp: m.comp, range: m.range };
    }
    this.note('result', '');
    this.note('status', t('Preparing the source and sending it...'));
    setDisabled(this.runBtn, true);
    try {
      const a = await comfy.run({ workflow: w.id, slots: f.read(), sources, reuse: true, land: true });
      this.follow(a.job);
    } catch (e) {
      this.note('status', comfyError(e));
      setDisabled(this.runBtn, false);
    }
  }

  private async retry(): Promise<void> {
    if (!this.job) return;
    this.note('result', '');
    setDisabled(this.retryBtn, true);
    try {
      this.follow((await comfy.retry(this.job.id)).job);
    } catch (e) {
      this.note('status', comfyError(e));
      setDisabled(this.retryBtn, false);
    }
  }

  private async cancel(): Promise<void> {
    if (!this.job) return;
    setDisabled(this.cancelBtn, true);
    try {
      this.apply({ job: (await comfy.cancel(this.job.id)).job });
    } catch (e) {
      this.note('status', comfyError(e));
      setDisabled(this.cancelBtn, false);
    }
  }

  private follow(job: ComfyJob): void {
    setHidden(this.preview, true);
    this.apply({ job });
    if (!this.finished(job)) this.schedule();
  }

  private schedule(): void {
    window.clearTimeout(this.timer);
    if (!this.visible) return;
    this.timer = window.setTimeout(() => void this.poll(), POLL_MS);
  }

  private async poll(): Promise<void> {
    const j = this.job;
    if (!j) return;
    try {
      const a = await comfy.job(j.id);
      if (this.job?.id !== j.id) return;
      this.apply(a);
      if (!a.error && (!this.finished(a.job) || (a.job.state === 'done' && !a.landed))) this.schedule();
    } catch (e) {
      this.note('status', comfyError(e));
      this.schedule();
    }
  }

  private apply(a: ComfyJobAnswer): void {
    const j = a.job;
    this.job = j;
    const done = this.finished(j);
    const fill = q(this.el, '[data-automation-id="comfy.progress"]');
    const p = j.progress && j.progress.max > 0 ? j.progress.value / j.progress.max : 0;
    const width = `${Math.round((j.state === 'done' ? 1 : p) * 100)}%`;
    if (fill.style.width !== width) fill.style.width = width;
    let words = t(stateWords[j.state]);
    if (j.state === 'queued' && j.queue_position !== undefined) words += tf(', position {n}', { n: j.queue_position });
    if (j.state === 'running' && j.progress) words += tf(', step {v} of {max}', { v: j.progress.value, max: j.progress.max });
    if (j.cached) words += ' ' + t('(reused an earlier result)');
    if (j.retried) words += ' ' + t('(ran again after the server ran out of memory)');
    if (j.state === 'failed' && j.error) words += `: ${j.error.message}`;
    if (j.seed_used !== undefined) words += '. ' + tf('Seed {n}', { n: j.seed_used });
    this.note('status', `${words}.`);
    if (a.preview?.image) {
      if (this.preview.src !== a.preview.image) void swapMedia(this.preview, a.preview.image).then(() => setHidden(this.preview, false), () => undefined);
    }
    if (a.error) {
      this.note('result', a.error);
    } else if (a.landed) {
      const n = a.landed.layers.length;
      this.note('result', n ? tf('Added {n} layer(s) above the source layer.', { n }) : tf('Imported {n} item(s) into the project.', { n: a.landed.items.length }));
    } else if (j.state === 'done') {
      this.note('result', t('Bringing the result into the project...'));
    }
    setDisabled(this.runBtn, !done || !this.current());
    setDisabled(this.cancelBtn, done);
    setDisabled(this.retryBtn, !done);
    setClass(this.el, 'is-busy', !done);
  }
}
