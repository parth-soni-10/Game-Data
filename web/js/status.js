// Status page: reads /api/status and draws the real site, dashboard and
// download checks, the last release publish time and the check time. Every
// value uses textContent; failures show a plain error with a retry button.
const RELEASE_PREFIX = 'https://github.com/parth-soni-10/Game-Data/releases/';

function safeLink(url) {
  const text = String(url || '').trim();
  return text.startsWith(RELEASE_PREFIX) && !/\s/.test(text) ? text : '';
}

export function formatStatusTime(iso) {
  const ms = Date.parse(String(iso || ''));
  if (!Number.isFinite(ms)) return '';
  try {
    return new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  } catch (_) {
    return new Date(ms).toISOString();
  }
}

export function statusSummaryText(data) {
  if (!data || typeof data !== 'object') return '';
  return data.ok === true
    ? 'All checked services are available.'
    : 'One or more checked services are unavailable right now.';
}

export function releaseStatusText(release) {
  if (!release || !release.tag || !release.publishedAt) {
    return 'Last release publish time is not available right now.';
  }
  const when = formatStatusTime(release.publishedAt);
  if (!when) return 'Last release publish time is not available right now.';
  const suffix = release.source === 'baked' ? ' (from the deployed release.json fallback)' : '';
  return `Last release: ${release.tag} published ${when}${suffix}`;
}

function make(doc, tag, className, text) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function get(doc, id) {
  return doc && typeof doc.getElementById === 'function' ? doc.getElementById(id) : null;
}

export function renderStatusData(doc, data) {
  const summary = get(doc, 'status-summary');
  const list = get(doc, 'status-list');
  const releaseText = get(doc, 'status-release-text');
  const releaseLink = get(doc, 'status-release-link');
  const checked = get(doc, 'status-checked');
  if (!doc || !data || typeof data !== 'object') return false;
  if (summary) {
    summary.textContent = statusSummaryText(data);
    if (summary.classList) {
      summary.classList.toggle('is-ok', data.ok === true);
      summary.classList.toggle('is-bad', data.ok !== true);
    }
  }
  const components = data.components && typeof data.components === 'object' ? data.components : {};
  const rows = [
    ['site', 'Website'],
    ['dashboard', 'Web dashboard'],
    ['download', 'Windows download'],
  ];
  if (list) {
    list.textContent = '';
    rows.forEach(([id, name]) => {
      const component = components[id];
      if (!component || typeof component !== 'object') return;
      const ok = component.ok === true;
      const li = make(doc, 'li', `status-item ${ok ? 'is-ok' : 'is-bad'}`);
      const head = make(doc, 'div', 'status-item__head');
      head.appendChild(make(doc, 'span', 'status-item__name', name));
      head.appendChild(make(doc, 'span', ok ? 'status-item__state' : 'status-item__badge', ok ? 'Operational' : 'Unavailable'));
      li.appendChild(head);
      li.appendChild(make(doc, 'p', 'status-item__detail', String(component.detail || (ok ? 'Responded' : 'Did not respond'))));
      const href = id === 'download' ? safeLink(component.url) : '';
      if (href) {
        const link = make(doc, 'a', 'status-item__link', 'Open the latest Windows download');
        link.href = href;
        link.setAttribute('rel', 'noopener noreferrer');
        li.appendChild(link);
      }
      list.appendChild(li);
    });
  }
  if (releaseText) releaseText.textContent = releaseStatusText(data.release);
  if (releaseLink) {
    const href = safeLink(data.release && data.release.url);
    if (href) {
      releaseLink.href = href;
      releaseLink.hidden = false;
      releaseLink.textContent = `Read the ${data.release.tag} release notes`;
    } else {
      releaseLink.hidden = true;
      releaseLink.removeAttribute('href');
      releaseLink.textContent = '';
    }
  }
  if (checked) {
    const when = formatStatusTime(data.checkedAt);
    checked.textContent = when ? `Checked ${when}. Refreshes each time this page loads.` : '';
  }
  return true;
}

function showState(doc, state) {
  const loading = get(doc, 'status-loading');
  const error = get(doc, 'status-error');
  const content = get(doc, 'status-content');
  if (loading) loading.hidden = state !== 'loading';
  if (error) error.hidden = state !== 'error';
  if (content) content.hidden = state !== 'ready';
}

export async function initStatusPage(doc = document, fetchImpl = globalThis.fetch) {
  const retry = get(doc, 'status-retry');
  async function load() {
    showState(doc, 'loading');
    if (typeof fetchImpl !== 'function') {
      showState(doc, 'error');
      return { ok: false, error: 'offline' };
    }
    try {
      const res = await fetchImpl('/api/status', { headers: { accept: 'application/json' }, cache: 'no-store' });
      if (!res || !res.ok) throw new Error('status request failed');
      const data = await res.json();
      if (!data || typeof data.ok !== 'boolean' || !data.components || typeof data.components !== 'object') {
        throw new Error('bad status answer');
      }
      renderStatusData(doc, data);
      showState(doc, 'ready');
      return { ok: true, status: data };
    } catch (_) {
      showState(doc, 'error');
      return { ok: false, error: 'unavailable' };
    }
  }
  if (retry) retry.addEventListener('click', () => { load(); });
  return load();
}

if (typeof document !== 'undefined') {
  const boot = () => initStatusPage(document, typeof fetch === 'function' ? fetch : undefined);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot, { once: true });
  else boot();
}
