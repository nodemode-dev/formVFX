export interface CompPreset {
  id: string;
  name: string;
  width: number;
  height: number;
  pixelAspect: number;
  frameRate: number;
}

export interface PixelAspect {
  value: number;
  name: string;
}

export interface CompCatalog {
  presets: CompPreset[];
  pixelAspects: PixelAspect[];
}

export interface CompFields {
  name: string;
  width: number;
  height: number;
  pixelAspect: number;
  frameRate: number;
  startTime: number;
  duration: number;
  background: string;
  anchor: number;
  preserveFrameRate: boolean;
  preserveResolution: boolean;
  shutterAngle: number;
  shutterPhase: number;
  motionBlurSamples: number;
  adaptiveSampleLimit: number;
  renderer: 'classic3d' | 'advanced3d';
}

export const FRAME_RATES = [8, 12, 15, 23.976, 24, 25, 29.97, 30, 48, 50, 59.94, 60, 120];

export const LIMITS = {
  size: [4, 30000],
  frameRate: [1, 999],
  shutterAngle: [0, 720],
  shutterPhase: [-360, 360],
  samples: [2, 64],
  adaptiveSamples: [16, 256],
} as const;

const near = (a: number, b: number, eps = 1e-3): boolean => Math.abs(a - b) < eps;

export function matchPreset(presets: CompPreset[], f: Pick<CompFields, 'width' | 'height' | 'pixelAspect' | 'frameRate'>): string {
  const hit = presets.find((p) => p.width === f.width && p.height === f.height && near(p.pixelAspect, f.pixelAspect) && near(p.frameRate, f.frameRate));
  return hit ? hit.id : 'custom';
}

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

export function aspectLabel(width: number, height: number, pixelAspect = 1): string {
  const w = Math.round(width * pixelAspect);
  if (w <= 0 || height <= 0) return '';
  const ratio = w / height;
  const g = gcd(w, height);
  const [a, b] = [w / g, height / g];
  const simple = a <= 64 && b <= 64 ? `${a}:${b} ` : '';
  return `${simple}(${ratio.toFixed(2)})`;
}

export function bitsPerChannel(bitDepth: string): number {
  const n = parseInt(bitDepth, 10);
  return n === 16 || n === 32 ? n : 8;
}

export function frameBytes(width: number, height: number, bitDepth: string): number {
  return width * height * 4 * (bitsPerChannel(bitDepth) / 8);
}

export function bytesLabel(n: number): string {
  if (n >= 1024 * 1024 * 1024) return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
  if (n >= 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

export function rateLabel(fps: number): string {
  return Number.isInteger(fps) ? String(fps) : String(Number(fps.toFixed(3)));
}

export function lockedPartner(changed: 'width' | 'height', value: number, ratio: number): number {
  const v = changed === 'width' ? value / ratio : value * ratio;
  return Math.min(LIMITS.size[1], Math.max(LIMITS.size[0], Math.round(v)));
}

export function inRange(v: number, [lo, hi]: readonly [number, number]): boolean {
  return Number.isFinite(v) && v >= lo && v <= hi;
}

export function compParams(f: CompFields, mode: 'new' | 'settings'): Record<string, unknown> {
  const base: Record<string, unknown> = {
    name: f.name.trim() || undefined,
    width: f.width,
    height: f.height,
    pixelAspect: f.pixelAspect,
    frameRate: f.frameRate,
    startTime: f.startTime,
    duration: f.duration,
    background: f.background,
    preserveFrameRate: f.preserveFrameRate,
    preserveResolution: f.preserveResolution,
    shutterAngle: f.shutterAngle,
    shutterPhase: f.shutterPhase,
    motionBlurSamples: f.motionBlurSamples,
    adaptiveSampleLimit: f.adaptiveSampleLimit,
    renderer: f.renderer,
  };
  if (mode === 'settings') base.anchor = f.anchor;
  return Object.fromEntries(Object.entries(base).filter(([, v]) => v !== undefined));
}
