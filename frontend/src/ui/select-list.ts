import { el, setHidden, setText } from './dom';
import { icon } from './icons';

const PAD = 4;
const LETTERS_MS = 700;

let pop: HTMLElement | null = null;
let owner: HTMLSelectElement | null = null;
let picked = -1;
let typed = '';
let typedAt = 0;

const items = (): HTMLButtonElement[] => Array.from(pop?.querySelectorAll<HTMLButtonElement>('.cv-dd-item:not(:disabled)') ?? []);

function mark(next: number, scroll = true): void {
  const all = items();
  all[picked]?.classList.remove('is-picked');
  picked = all.length ? (next + all.length) % all.length : -1;
  all[picked]?.classList.add('is-picked');
  if (scroll) all[picked]?.scrollIntoView({ block: 'nearest' });
}

function close(): void {
  if (!owner || !pop) return;
  owner.removeAttribute('aria-expanded');
  owner = null;
  setHidden(pop, true);
}

function choose(select: HTMLSelectElement, value: string): void {
  close();
  if (select.value === value) return;
  select.value = value;
  select.dispatchEvent(new Event('input', { bubbles: true }));
  select.dispatchEvent(new Event('change', { bubbles: true }));
}

function row(select: HTMLSelectElement, option: HTMLOptionElement): HTMLElement {
  const item = el<HTMLButtonElement>(`<button class="cv-dd-item" type="button" role="option" tabindex="-1"><span></span>${icon('check', 14)}</button>`);
  setText(item.querySelector('span') as HTMLElement, option.textContent ?? '');
  item.disabled = option.disabled;
  const on = option.selected || option.dataset.on !== undefined;
  item.classList.toggle('is-chosen', on);
  item.setAttribute('aria-selected', String(on));
  if (!option.disabled) item.addEventListener('pointerenter', () => mark(items().indexOf(item), false));
  item.addEventListener('click', () => choose(select, option.value));
  return item;
}

function open(select: HTMLSelectElement): void {
  if (!pop) {
    pop = el('<div class="cv-dd-pop" role="listbox" hidden></div>');
    pop.addEventListener('mousedown', (e) => e.preventDefault());
    document.getElementById('overlay-root')?.appendChild(pop);
  }
  const rows: HTMLElement[] = [];
  for (const node of Array.from(select.children)) {
    if (node instanceof HTMLOptGroupElement) {
      const head = el('<div class="cv-dd-head"></div>');
      setText(head, node.label);
      rows.push(head);
    }
    if (node instanceof HTMLHRElement) rows.push(el('<div class="cv-menu-sep" role="separator"></div>'));
    const options = node instanceof HTMLOptGroupElement ? Array.from(node.children) : [node];
    for (const o of options) if (o instanceof HTMLOptionElement && !o.hidden) rows.push(row(select, o));
  }
  if (!rows.length) return;
  pop.replaceChildren(...rows);
  owner = select;
  select.setAttribute('aria-expanded', 'true');
  pop.style.visibility = 'hidden';
  setHidden(pop, false);
  const r = select.getBoundingClientRect();
  const below = window.innerHeight - r.bottom - 2 * PAD;
  const above = r.top - 2 * PAD;
  pop.style.minWidth = `${Math.round(r.width)}px`;
  pop.style.maxHeight = '';
  const down = below >= Math.min(pop.scrollHeight, 320) || below >= above;
  pop.style.maxHeight = `${Math.floor(Math.min(window.innerHeight * 0.6, down ? below : above))}px`;
  pop.style.left = `${Math.round(Math.max(PAD, Math.min(r.left, window.innerWidth - pop.offsetWidth - PAD)))}px`;
  pop.style.top = `${Math.round(down ? r.bottom + PAD : r.top - PAD - pop.offsetHeight)}px`;
  picked = -1;
  mark(Math.max(0, items().findIndex((i) => i.classList.contains('is-chosen'))));
  pop.style.visibility = '';
}

function letter(key: string): void {
  const now = performance.now();
  typed = now - typedAt < LETTERS_MS ? typed + key.toLowerCase() : key.toLowerCase();
  typedAt = now;
  const all = items();
  const from = typed.length === 1 ? picked + 1 : picked;
  for (let i = 0; i < all.length; i += 1) {
    const at = (from + i) % all.length;
    if ((all[at].textContent ?? '').trim().toLowerCase().startsWith(typed)) {
      mark(at);
      return;
    }
  }
}

const ours = (t: EventTarget | null): HTMLSelectElement | null => {
  const s = t instanceof Element ? t.closest('select') : null;
  return s && !s.multiple && s.size < 2 && !s.disabled && s.dataset.native === undefined && !s.classList.contains('cv-dd-native') ? s : null;
};

export function listSelects(): void {
  document.addEventListener('mousedown', (e) => {
    const select = ours(e.target);
    if (!select || e.button !== 0) return;
    e.preventDefault();
    const again = owner === select;
    close();
    select.focus({ preventScroll: true });
    if (!again) open(select);
  }, true);
  document.addEventListener('pointerdown', (e) => {
    if (owner && !pop?.contains(e.target as Node) && ours(e.target) !== owner) close();
  }, true);
  document.addEventListener('keydown', (e) => {
    if (!owner) {
      const select = ours(e.target);
      if (!select || e.ctrlKey || e.metaKey || ![' ', 'ArrowDown', 'ArrowUp'].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      open(select);
      return;
    }
    if (e.ctrlKey || e.metaKey) return;
    e.stopPropagation();
    if (e.key === 'Tab') {
      close();
      return;
    }
    e.preventDefault();
    if (e.key === 'Escape') close();
    else if (e.key === 'ArrowDown') mark(picked + 1);
    else if (e.key === 'ArrowUp') mark(picked - 1);
    else if (e.key === 'Home') mark(0);
    else if (e.key === 'End') mark(-1);
    else if (e.key === 'Enter' || e.key === ' ') items()[picked]?.click();
    else if (e.key.length === 1) letter(e.key);
  }, true);
  document.addEventListener('keydown', (e) => {
    const select = ours(e.target);
    if (owner || e.defaultPrevented || !select || e.key !== 'Enter' || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    open(select);
  });
  window.addEventListener('resize', close);
  window.addEventListener('blur', close);
  document.addEventListener('scroll', (e) => { if (!pop?.contains(e.target as Node)) close(); }, true);
}
