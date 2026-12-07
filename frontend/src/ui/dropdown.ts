import { el, setHidden, setText } from './dom';
import { icon } from './icons';

export function enhanceSelect(select: HTMLSelectElement, opts: { search?: string; onHover?: (value: string | null) => void } = {}): HTMLButtonElement {
  const btn = el<HTMLButtonElement>(`<button class="cv-dd-btn" type="button" aria-haspopup="listbox" aria-expanded="false"><span class="cv-dd-label"></span>${icon('chevronDown', 12)}</button>`);
  const pop = el(`<div class="cv-dd-pop" role="listbox" hidden>${opts.search ? '<input class="cv-dd-search" type="search">' : ''}<div class="cv-dd-list"></div></div>`);
  const list = pop.querySelector('.cv-dd-list') as HTMLElement, search = pop.querySelector('.cv-dd-search') as HTMLInputElement | null;
  if (search) { search.placeholder = opts.search as string; search.setAttribute('aria-label', opts.search as string); }
  btn.setAttribute('aria-label', select.getAttribute('aria-label') ?? '');
  for (const c of Array.from(select.classList)) if (c !== 'cv-dd-native' && c !== 'fx-select') btn.classList.add(c);
  if (select.dataset.automationId) btn.dataset.automationId = `${select.dataset.automationId}.button`;
  new MutationObserver(() => label()).observe(select, { childList: true, subtree: true });
  btn.title = select.title;
  select.classList.add('cv-dd-native');
  select.tabIndex = -1;
  select.after(btn);
  const host = document.getElementById('overlay-root');
  if (host) host.appendChild(pop); else document.body.appendChild(pop);
  let picked = 0;
  const label = (): void => { setText(btn.querySelector('.cv-dd-label') as HTMLElement, select.selectedOptions[0]?.textContent ?? ''); if (btn.disabled !== select.disabled) btn.disabled = select.disabled; };
  const proto = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value') as PropertyDescriptor;
  Object.defineProperty(select, 'value', { configurable: true, get() { return proto.get?.call(select); }, set(v) { proto.set?.call(select, v); label(); } });
  const disabled = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'disabled') as PropertyDescriptor;
  Object.defineProperty(select, 'disabled', { configurable: true, get() { return disabled.get?.call(select); }, set(v) { disabled.set?.call(select, v); label(); } });
  select.addEventListener('change', label);
  const fill = (): void => {
    const q = search?.value.trim().toLowerCase() ?? '';
    list.textContent = '';
    for (const node of Array.from(select.children)) {
      const group = node instanceof HTMLOptGroupElement ? node : null, options = group ? Array.from(group.children) as HTMLOptionElement[] : [node as HTMLOptionElement];
      const shown = options.filter((o) => !o.hidden && (!q || (o.textContent ?? '').toLowerCase().includes(q)));
      if (!shown.length) continue;
      if (group && !q) { const head = el('<div class="cv-dd-head"></div>'); setText(head, group.label); list.appendChild(head); }
      for (const o of shown) {
        const item = el<HTMLButtonElement>(`<button class="cv-dd-item" type="button" role="option"><span></span>${icon('check', 14)}</button>`);
        setText(item.querySelector('span') as HTMLElement, o.textContent ?? '');
        item.dataset.value = o.value;
        item.classList.toggle('is-chosen', o.value === select.value);
        item.setAttribute('aria-selected', String(o.value === select.value));
        item.addEventListener('click', () => { if (select.value !== o.value) { select.value = o.value; select.dispatchEvent(new Event('change', { bubbles: true })); } close(); btn.focus(); });
        item.addEventListener('pointerenter', () => { picked = Array.from(list.querySelectorAll('.cv-dd-item')).indexOf(item); mark(); opts.onHover?.(o.value); });
        list.appendChild(item);
      }
    }
    const items = Array.from(list.querySelectorAll<HTMLElement>('.cv-dd-item'));
    picked = Math.max(0, items.findIndex((i) => i.classList.contains('is-chosen')));
    if (q) picked = 0;
    mark();
  };
  const mark = (): void => { list.querySelectorAll<HTMLElement>('.cv-dd-item').forEach((i, n) => i.classList.toggle('is-picked', n === picked)); };
  const close = (): void => { if (pop.hidden) return; setHidden(pop, true); btn.setAttribute('aria-expanded', 'false'); opts.onHover?.(null); };
  const open = (): void => {
    btn.dispatchEvent(new CustomEvent('cv-dd-open'));
    if (search) search.value = '';
    fill();
    setHidden(pop, false);
    btn.setAttribute('aria-expanded', 'true');
    const r = btn.getBoundingClientRect(), below = window.innerHeight - r.bottom - 12, above = r.top - 12;
    const down = below >= Math.min(pop.scrollHeight, 320) || below >= above;
    pop.style.maxHeight = `${Math.round(Math.min(window.innerHeight * 0.6, down ? below : above))}px`;
    pop.style.minWidth = `${Math.round(r.width)}px`;
    pop.style.left = `${Math.round(Math.max(4, Math.min(r.left, window.innerWidth - pop.offsetWidth - 4)))}px`;
    pop.style.top = down ? `${Math.round(r.bottom + 4)}px` : '';
    pop.style.bottom = down ? '' : `${Math.round(window.innerHeight - r.top + 4)}px`;
    (search ?? (list.querySelector('.is-chosen') as HTMLElement | null) ?? btn).focus();
    (list.querySelector('.is-chosen') as HTMLElement | null)?.scrollIntoView({ block: 'nearest' });
  };
  btn.addEventListener('click', () => (pop.hidden ? open() : close()));
  btn.addEventListener('keydown', (e) => { if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && pop.hidden) { e.preventDefault(); open(); } });
  search?.addEventListener('input', () => { fill(); opts.onHover?.(null); });
  list.addEventListener('pointerleave', () => opts.onHover?.(null));
  pop.addEventListener('keydown', (e) => {
    const items = Array.from(list.querySelectorAll<HTMLElement>('.cv-dd-item'));
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); btn.focus(); return; }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (items.length) { picked = (picked + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length; mark(); items[picked].scrollIntoView({ block: 'nearest' }); opts.onHover?.(items[picked].dataset.value ?? null); } return; }
    if (e.key === 'Enter') { e.preventDefault(); items[picked]?.click(); }
  });
  document.addEventListener('pointerdown', (e) => { if (!pop.hidden && !pop.contains(e.target as Node) && !btn.contains(e.target as Node)) close(); }, true);
  window.addEventListener('resize', close);
  document.addEventListener('scroll', (e) => { if (!pop.contains(e.target as Node)) close(); }, true);
  label();
  return btn;
}
