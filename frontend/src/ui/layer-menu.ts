import type { Ctx } from '../app/ctx';
import type { MenuNode } from '../engine/types';
import { contextMenu, type PopupEntry } from './popup';

function entries(ctx: Ctx, nodes: MenuNode[]): PopupEntry[] {
  const out: PopupEntry[] = [];
  for (const n of nodes) {
    if (n.type === 'separator') {
      if (out.length && out[out.length - 1] !== '-') out.push('-');
      continue;
    }
    if (n.type === 'submenu') {
      const kids = entries(ctx, n.children || []);
      if (kids.some((k) => k !== '-')) out.push({ label: n.label || '', children: kids });
      continue;
    }
    const cmd = n.command || '';
    const params = n.params ?? null;
    const rename = cmd === 'layer.rename' && !params;
    out.push({
      label: n.label || cmd,
      shortcut: n.shortcut,
      enabled: n.enabled !== false && !!cmd,
      checked: n.checked ?? undefined,
      id: cmd ? `layermenu.cmd.${cmd}` : undefined,
      run: rename
        ? () => {
            const id = ctx.store.state?.selection.layers[0];
            if (id === undefined) return;
            ctx.ui.emit('showPanel', 'timeline');
            ctx.ui.emit('renameLayer', id);
          }
        : () => void ctx.invoke(cmd, params as Record<string, unknown> | null),
    });
  }
  while (out[out.length - 1] === '-') out.pop();
  return out;
}

/** The layer context menu of the Timeline and the Composition viewer, built by the engine (menu.bar with context layer)
 *  so its enabled and checked states follow the selection. */
export async function openLayerMenu(ctx: Ctx, x: number, y: number, extra: PopupEntry[] = []): Promise<void> {
  let items: PopupEntry[];
  try {
    items = entries(ctx, await ctx.client.call<MenuNode[]>('menu.bar', { context: 'layer' }));
  } catch {
    items = [{ label: 'The engine is not answering', enabled: false }];
  }
  contextMenu(x, y, extra.length ? [...items, '-', ...extra] : items);
}

/** Selects the layer for a right-click unless it is already part of the selection, so a multi-selection survives. */
export async function selectForMenu(ctx: Ctx, id: number): Promise<void> {
  if (ctx.store.state?.selection.layers.includes(id)) return;
  await ctx.run('layer.select', { layers: [id] });
}

/** The font's own variable axes for a text animator, then All Font Axes; disabled when the font has none. */
export function fontAxisEntry(ctx: Ctx, layer: number, animator?: number): PopupEntry {
  return {
    label: 'Variable Font Axes',
    children: async () => {
      const r = await ctx.run<{ axes?: Array<{ tag: string; name: string }> }>('text.fontFeatures', { layer }, true);
      const axes = r?.axes ?? [];
      if (!axes.length) return [{ label: 'This font has no variable axes', enabled: false }];
      const add = (axis: string): void => void ctx.run('text.animatorFontAxes', { layer, axis, animator: animator ?? 'new' });
      return [...axes.map((a) => ({ label: a.name, run: () => add(a.tag) })), '-', { label: 'All Font Axes', run: () => add('all') }];
    },
  };
}
