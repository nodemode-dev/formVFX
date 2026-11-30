import { LOCAL_HEADERS } from '../engine/client';
import { el, q } from './dom';

async function noticesText(): Promise<string> {
  const res = await fetch('/api/notices', { headers: LOCAL_HEADERS });
  if (!res.ok) throw new Error(res.status === 404 ? 'The third-party notices are not in this build.' : `The notices could not be read (${res.status}).`);
  return res.text();
}

/** A closed "Third-party notices" section that loads the full licence texts from the engine the first time it opens. */
export function thirdPartyNotices(): HTMLElement {
  const section = el<HTMLDetailsElement>('<details class="fx-notices"><summary>Third-party notices</summary><pre class="fx-report fx-notices-text" tabindex="0">Loading the notices...</pre></details>');
  const text = q(section, '.fx-notices-text');
  let loaded = false;
  section.addEventListener('toggle', () => {
    if (!section.open || loaded) return;
    loaded = true;
    noticesText()
      .then((body) => { text.textContent = body; })
      .catch((e: unknown) => {
        loaded = false;
        text.textContent = e instanceof Error ? e.message : String(e);
      });
  });
  return section;
}
