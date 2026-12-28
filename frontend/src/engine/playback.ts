import type { Client } from './client';
import { Emitter } from './events';
import type { Frame, FrameStream } from './frames';
import { prefNumber } from './pref-values';
import type { Store } from './store';
import type { Comp } from './types';

export interface PlaybackEvents {
  frame: { time: number; frame: Frame | ImageBitmap | null };
  state: { playing: boolean; cached: number; total: number };
  time: number;
}

interface Cached {
  bitmap: ImageBitmap;
  time: number;
}

const MAX_CACHED = 600;
const AHEAD_MIN = 60;
const AHEAD_MS = 500;
const RETRY_MS = 250;
const IDLE_MS = 2000;
const IDLE_KEY = 'formvfx_cache_idle';

function readIdle(): boolean {
  try {
    return localStorage.getItem(IDLE_KEY) !== '0';
  } catch {
    return true;
  }
}

export class Playback {
  readonly events = new Emitter<PlaybackEvents>();
  private cache = new Map<string, Cached>();
  private cacheRev = -1;
  private cacheSide = 0;
  private cacheGen = 0;
  playing = false;
  private start = 0;
  private from = 0;
  private times: number[] = [];
  private raf = 0;
  private audio: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  private audioGen = 0;
  private rangeId = 0;
  private pending = new Set<string>();
  private asked = 0;
  private head = 0;
  loop = true;
  includeAudio = true;
  maxSide = 960;
  cacheWhenIdle = readIdle();
  private idleTimer = 0;
  private shown: ImageBitmap | null = null;

  constructor(private readonly client: Client, private readonly store: Store, private readonly frames: FrameStream) {
    frames.onRange = (f) => {
      if (f.id !== this.rangeId) return;
      void this.keep(f);
    };
    frames.onRangeDone = (id) => {
      if (id === this.rangeId) this.pending.clear();
    };
    client.events.on('changed', (ev) => {
      if (ev.edited) {
        if (this.rangeId) this.halt();
        this.purge(true);
        this.cacheRev = Number(ev.revision ?? -1);
      }
      this.idleSoon();
    });
    client.events.on('purgeCaches', () => {
      if (this.rangeId) this.halt();
      this.purge(true);
    });
    store.events.on('state', () => this.idleSoon());
    document.addEventListener('visibilitychange', () => this.idleSoon());
  }

  setCacheWhenIdle(on: boolean): void {
    this.cacheWhenIdle = on;
    try {
      localStorage.setItem(IDLE_KEY, on ? '1' : '0');
    } catch {
      void 0;
    }
    if (on) this.idleSoon();
    else if (!this.playing && this.rangeId) this.halt();
  }

  private halt(): void {
    this.frames.cancel();
    this.rangeId = 0;
    this.pending.clear();
  }

  private upcoming(comp: Comp, from: number): number[] {
    const fps = comp.frameRate || 30;
    const [wa0, wa1] = comp.workArea;
    const at = Math.round(from * fps) / fps - 1e-6;
    const all = Array.from({ length: Math.max(1, Math.round((wa1 - wa0) * fps)) }, (_, i) => Math.round((wa0 + i / fps) * fps) / fps);
    return [...all.filter((t) => t >= at), ...all.filter((t) => t < at)].slice(0, MAX_CACHED);
  }

  private ask(comp: Comp, from: number, least = 1): void {
    this.asked = performance.now();
    const missing = this.upcoming(comp, from).filter((t) => !this.cache.has(this.key(t)));
    if (missing.length < least) return;
    this.pending = new Set(missing.map((t) => this.key(t)));
    this.rangeId = this.frames.range(missing, { comp: comp.id, maxSide: this.maxSide });
  }

  private idleSoon(): void {
    window.clearTimeout(this.idleTimer);
    if (this.cacheWhenIdle) this.idleTimer = window.setTimeout(() => this.idleFill(), IDLE_MS);
  }

  private idleFill(): void {
    const comp = this.store.comp;
    if (!this.cacheWhenIdle || this.playing || document.hidden || !comp) return;
    const rev = this.store.state?.revision ?? -1;
    if (rev !== this.cacheRev || this.cacheSide !== this.maxSide) {
      this.purge(true);
      this.cacheRev = rev;
      this.cacheSide = this.maxSide;
    }
    const [wa0, wa1] = comp.workArea;
    const t0 = Math.max(wa0, Math.min(this.store.time, wa1));
    const wanted = this.upcoming(comp, t0);
    if (wanted.every((t) => this.cache.has(this.key(t)))) return;
    this.times = wanted;
    this.ask(comp, t0);
    this.emitState();
  }

  private key(t: number): string {
    return t.toFixed(5);
  }

  lend(bmp: ImageBitmap): void {
    this.shown = bmp;
  }

  release(bmp: ImageBitmap): void {
    if (this.shown === bmp) this.shown = null;
    for (const c of this.cache.values()) if (c.bitmap === bmp) return;
    bmp.close();
  }

  private drop(bmp: ImageBitmap): void {
    if (bmp !== this.shown) bmp.close();
  }

  private purge(force = false): void {
    const rev = this.store.state?.revision ?? -1;
    if (force || rev !== this.cacheRev) {
      for (const c of this.cache.values()) this.drop(c.bitmap);
      this.cache.clear();
      this.cacheGen++;
      this.cacheRev = rev;
      this.emitState();
    }
  }

  cachedTimes(): number[] {
    return [...this.cache.values()].map((c) => c.time);
  }

  private evict(): void {
    const [wa0, wa1] = this.store.comp?.workArea ?? [0, 0];
    const at = Math.max(wa0, Math.min(this.playing ? this.head : this.store.time, wa1));
    let last = '';
    let far = -Infinity;
    for (const [k, c] of this.cache) {
      const ahead = c.time - at + (c.time > at - 1e-6 ? 0 : wa1 - wa0);
      if (ahead > far) {
        far = ahead;
        last = k;
      }
    }
    const old = this.cache.get(last)?.bitmap;
    this.cache.delete(last);
    if (old) this.drop(old);
  }

  private async keep(f: Frame): Promise<void> {
    const img = new ImageData(new Uint8ClampedArray(f.pixels), f.width, f.height);
    const gen = this.cacheGen;
    const bitmap = await createImageBitmap(img);
    if (gen !== this.cacheGen) {
      bitmap.close();
      return;
    }
    const key = this.key(f.time);
    const old = this.cache.get(key)?.bitmap;
    if (old) this.drop(old);
    else if (this.cache.size >= MAX_CACHED) this.evict();
    this.cache.set(key, { bitmap, time: f.time });
    this.pending.delete(key);
    this.emitState();
  }

  private emitState(): void {
    this.events.emit('state', { playing: this.playing, cached: this.cache.size, total: this.times.length });
  }

  async toggle(): Promise<void> {
    if (this.playing) this.stop(true);
    else await this.play();
  }

  async play(): Promise<void> {
    const comp = this.store.comp;
    if (!comp) return;
    const rev = this.store.state?.revision ?? -1;
    if (rev !== this.cacheRev || this.cacheSide !== this.maxSide) {
      this.purge(true);
      this.cacheRev = rev;
      this.cacheSide = this.maxSide;
    }
    const fps = comp.frameRate || 30;
    const [wa0, wa1] = comp.workArea;
    let t0 = this.store.time;
    if (t0 < wa0 || t0 >= wa1 - 1e-6) t0 = wa0;
    const n = Math.max(1, Math.round((wa1 - t0) * fps));
    this.times = Array.from({ length: n }, (_, i) => Math.round((t0 + i / fps) * fps) / fps);
    this.head = t0;
    this.ask(comp, t0);
    this.playing = true;
    this.store.playing = true;
    this.from = t0;
    this.start = performance.now();
    this.emitState();
    if (this.includeAudio && comp.hasAudio) void this.startAudio(comp.id, t0, wa1 - t0);
    this.tick();
  }

  private async startAudio(comp: number, start: number, seconds: number): Promise<void> {
    const gen = ++this.audioGen;
    try {
      this.audio ??= new AudioContext();
      const limit = Math.min(600, Math.max(5, prefNumber('audio.previewSeconds', 120)));
      const res = await fetch(`/api/audio?comp=${comp}&start=${start}&seconds=${Math.min(seconds, limit)}&rate=${this.audio.sampleRate}`);
      if (!this.playing || gen !== this.audioGen) return;
      const buf = await this.audio.decodeAudioData(await res.arrayBuffer());
      if (!this.playing || gen !== this.audioGen) return;
      const src = this.audio.createBufferSource();
      src.buffer = buf;
      const level = this.audio.createGain();
      level.gain.value = Math.pow(10, Math.min(12, Math.max(-60, prefNumber('audio.previewVolume', 0))) / 20);
      src.connect(level).connect(this.audio.destination);
      const elapsed = (performance.now() - this.start) / 1000;
      src.start(0, Math.max(0, elapsed));
      this.source = src;
    } catch (e) {
      console.warn('[formvfx] audio preview failed', e);
    }
  }

  private stopAudio(): void {
    this.audioGen++;
    try {
      this.source?.stop();
    } catch {
      return;
    } finally {
      this.source = null;
    }
  }

  private tick = (): void => {
    if (!this.playing) return;
    const comp = this.store.comp;
    if (!comp) return this.stop(false);
    const fps = comp.frameRate || 30;
    const [wa0, wa1] = comp.workArea;
    let t = this.from + (performance.now() - this.start) / 1000;
    if (t >= wa1) {
      if (!this.loop) return this.stop(true);
      this.from = wa0;
      this.start = performance.now();
      this.stopAudio();
      if (this.includeAudio && comp.hasAudio) void this.startAudio(comp.id, wa0, wa1 - wa0);
      t = wa0;
    }
    const last = Math.round(wa0 * fps) + Math.max(1, Math.round((wa1 - wa0) * fps)) - 1;
    const ft = Math.min(Math.round(t * fps), last) / fps;
    const waited = performance.now() - this.asked;
    this.head = ft;
    const hit = this.cache.get(this.key(ft));
    if (hit) {
      this.events.emit('frame', { time: ft, frame: hit.bitmap });
      this.events.emit('time', ft);
      if (!this.pending.size && waited > AHEAD_MS) this.ask(comp, ft, AHEAD_MIN);
    } else {
      this.from = ft;
      this.start = performance.now();
      if (!this.pending.has(this.key(ft)) && waited > RETRY_MS) this.ask(comp, ft);
    }
    this.raf = requestAnimationFrame(this.tick);
  };

  stop(commit: boolean): void {
    if (!this.playing) return;
    this.playing = false;
    this.store.playing = false;
    cancelAnimationFrame(this.raf);
    this.stopAudio();
    this.halt();
    this.emitState();
    this.idleSoon();
    if (commit) {
      const comp = this.store.comp;
      const fps = comp?.frameRate || 30;
      const t = Math.round((this.from + (performance.now() - this.start) / 1000) * fps) / fps;
      const clamped = comp ? Math.min(Math.max(t, comp.workArea[0]), comp.workArea[1]) : t;
      void this.client.exec('time.set', { time: clamped });
    }
  }

  cachedFrame(t: number): ImageBitmap | null {
    return this.cache.get(this.key(t))?.bitmap ?? null;
  }
}
