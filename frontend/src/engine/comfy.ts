import { api } from './client';

export interface ComfySettings { address: string }

export interface ComfyHandshake {
  installed: boolean;
  supported?: boolean;
  message?: string;
  pack?: { name: string; version: string };
  comfyui?: { version: string; minimum: string; supported: boolean };
  device?: { name: string; vram_mb: number; ram_mb: number };
  memory_profile?: string;
}

export interface ComfySlot {
  name: string;
  type: string;
  required: boolean;
  default?: unknown;
  min?: number;
  max?: number;
  step?: number;
  choices?: string[];
  description?: string;
}

export interface ComfyWorkflow {
  id: string;
  version: number;
  title: string;
  task: string;
  description: string;
  media: string;
  slots: ComfySlot[];
  outputs: Array<{ name: string; kind: string; description: string }>;
  ready?: boolean;
}

export interface ComfyReadiness {
  ready: boolean;
  nodes: Array<{ class: string; present: boolean }>;
  packs: Array<{ name: string; present: boolean }>;
  models: Array<{ folder: string; file: string; present: boolean; size_mb: number; gated: boolean; source: string; place: string }>;
}

export interface ComfyJob {
  id: string;
  workflow: string;
  state: 'queued' | 'running' | 'done' | 'failed' | 'cancelled';
  queue_position?: number;
  progress?: { value: number; max: number; node?: string };
  seed_used?: number;
  cached?: boolean;
  retried?: boolean;
  outputs?: Array<{ name?: string; kind: string; files: Array<{ file_id: string; name: string }> }>;
  error?: { code: string; message: string };
}

export interface ComfyJobAnswer {
  job: ComfyJob;
  preview?: { step: number; steps: number; image: string };
  landed?: { items: number[]; layers: number[] };
  error?: string;
}

export type ComfySource = { layer: number; comp: number; range: [number, number] } | { path: string };

export interface ComfyRunRequest {
  workflow: string;
  slots: Record<string, unknown>;
  sources: Record<string, ComfySource>;
  reuse: boolean;
  land: boolean;
}

const json = (body: unknown): RequestInit => ({ body: JSON.stringify(body), headers: { 'content-type': 'application/json' } });

export const comfy = {
  settings: () => api<ComfySettings>('/api/comfy/settings'),
  saveSettings: (s: ComfySettings) => api<ComfySettings>('/api/comfy/settings', { method: 'PUT', ...json(s) }),
  handshake: () => api<ComfyHandshake>('/api/comfy/handshake'),
  workflows: () => api<{ workflows: ComfyWorkflow[] }>('/api/comfy/workflows'),
  readiness: (id: string) => api<ComfyReadiness>(`/api/comfy/workflows/${encodeURIComponent(id)}/readiness`),
  run: (req: ComfyRunRequest) => api<{ job: ComfyJob }>('/api/comfy/run', { method: 'POST', ...json(req) }),
  job: (id: string) => api<ComfyJobAnswer>(`/api/comfy/jobs/${encodeURIComponent(id)}`),
  cancel: (id: string) => api<{ job: ComfyJob }>(`/api/comfy/jobs/${encodeURIComponent(id)}/cancel`, { method: 'POST' }),
  retry: (id: string) => api<{ job: ComfyJob }>(`/api/comfy/jobs/${encodeURIComponent(id)}/retry`, { method: 'POST' }),
};

export function comfyError(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  try {
    const body = JSON.parse(raw) as { detail?: unknown; message?: string };
    const d = body.detail;
    if (typeof d === 'string') return d;
    if (d && typeof d === 'object' && 'message' in d) return String((d as { message: unknown }).message);
    if (body.message) return body.message;
  } catch {
    return raw || 'The engine did not answer.';
  }
  return raw || 'The engine did not answer.';
}
