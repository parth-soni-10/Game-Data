// Changelog page: reads /api/releases, renders every published GitHub release
// newest first and keeps the releases baked into the HTML when the request
// fails. Release notes are markdown from GitHub; all text is escaped here
// before any tags are added, so a release note cannot inject HTML or script.

export const RELEASES_URL = 'https://github.com/parth-soni-10/Game-Data/releases';
const RELEASE_PAGE = 'https://github.com/parth-soni-10/Game-Data/releases/tag/';
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const MARKER = '\uE000';

export function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function releaseUrl(tag) {
  return `${RELEASE_PAGE}${encodeURIComponent(tag)}`;
}

function isReleaseUrl(value) {
  if (typeof value !== 'string' || !value.trim() || /\s/.test(value)) return false;
  try {
    const url = new URL(value);
    return url.protocol === 'https:'
      && url.hostname === 'github.com'
      && url.pathname.startsWith('/parth-soni-10/Game-Data/releases/tag/');
  } catch (_) {
    return false;
  }
}

function normalizeAssets(value) {
  if (!Array.isArray(value)) return [];
  const base = 'https://github.com/parth-soni-10/Game-Data/releases/download/';
  const out = [];
  for (const raw of value.slice(0, 40)) {
    if (!raw || typeof raw !== 'object') continue;
    const name = typeof raw.name === 'string' ? raw.name.trim().slice(0, 160) : '';
    const url = typeof raw.url === 'string' ? raw.url.trim() : '';
    if (!name || !url.startsWith(base) || /\s/.test(url)) continue;
    const size = Number(raw.size);
    const sha = typeof raw.sha256 === 'string' ? raw.sha256.trim().toLowerCase() : '';
    out.push({
      name,
      url,
      size: Number.isFinite(size) && size >= 0 ? Math.round(size) : 0,
      sha256: /^[0-9a-f]{64}$/.test(sha) ? sha : '',
    });
  }
  return out;
}

export function normalizeRelease(raw) {
  if (!raw || typeof raw !== 'object' || raw.draft === true) return null;
  const tag = typeof raw.tag === 'string' ? raw.tag.trim() : '';
  if (!tag || tag.length > 120) return null;
  const time = Date.parse(typeof raw.published_at === 'string' ? raw.published_at : '');
  if (!Number.isFinite(time)) return null;
  const rawUrl = typeof raw.url === 'string' ? raw.url.trim() : '';
  return {
    tag,
    name: (typeof raw.name === 'string' && raw.name.trim()) || tag,
    url: isReleaseUrl(rawUrl) ? rawUrl : releaseUrl(tag),
    published_at: new Date(time).toISOString(),
    body: typeof raw.body === 'string' ? raw.body : '',
    prerelease: raw.prerelease === true,
    assets: normalizeAssets(raw.assets),
  };
}

export function normalizeReleases(list) {
  const seen = new Set();
  const clean = [];
  if (!Array.isArray(list)) return clean;
  for (const raw of list) {
    const release = normalizeRelease(raw);
    if (!release || seen.has(release.tag)) continue;
    seen.add(release.tag);
    clean.push(release);
  }
  return clean.sort((a, b) => {
    const byDate = Date.parse(b.published_at) - Date.parse(a.published_at);
    if (byDate !== 0) return byDate;
    return b.tag.localeCompare(a.tag);
  });
}

export function formatReleaseDate(iso) {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}`;
}

function addToken(tokens, html) {
  return `${MARKER}${tokens.push(html) - 1}${MARKER}`;
}

function restoreTokens(text, tokens) {
  const pattern = new RegExp(`${MARKER}(\\d+)${MARKER}`, 'g');
  let out = text;
  for (let pass = 0; pass <= tokens.length + 1; pass += 1) {
    const next = out.replace(pattern, (_, index) => tokens[Number(index)] ?? '');
    if (next === out) break;
    out = next;
  }
  return out;
}

function emphasis(text) {
  return text
    .replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>')
    .replace(/~~([^~\n]+)~~/g, '<del>$1</del>')
    .replace(/(^|[^*])\*([^*\n]+)\*(?!\*)/g, '$1<em>$2</em>');
}

function linkHtml(label, url, tokens) {
  const rawUrl = url
    .replace(/&amp;/g, '&')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>');
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return emphasis(label);
  } catch (_) {
    return emphasis(label);
  }
  return `<a href="${url}" rel="noopener noreferrer">${emphasis(label)}</a>`;
}

function inline(raw) {
  let text = escapeHtml(raw);
  const tokens = [];
  text = text.replace(/`([^`\n]+)`/g, (_, code) => addToken(tokens, `<code>${code}</code>`));
  text = text.replace(/\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g, (_, label, url) => {
    return addToken(tokens, linkHtml(label, url, tokens));
  });
  text = emphasis(text);
  return restoreTokens(text, tokens);
}

export function renderMarkdownToHtml(markdown) {
  const source = typeof markdown === 'string' ? markdown.replace(/\r\n?/g, '\n') : '';
  if (!source.trim()) return '';
  const lines = source.split('\n');
  const out = [];
  let paragraph = [];
  let index = 0;

  const flushParagraph = () => {
    if (!paragraph.length) return;
    out.push(`<p>${inline(paragraph.join(' '))}</p>`);
    paragraph = [];
  };

  while (index < lines.length) {
    const line = lines[index];
    if (/^\s*```/.test(line)) {
      flushParagraph();
      index += 1;
      const code = [];
      while (index < lines.length && !/^\s*```/.test(lines[index])) {
        code.push(lines[index]);
        index += 1;
      }
      if (index < lines.length) index += 1;
      out.push(`<pre><code>${escapeHtml(code.join('\n'))}</code></pre>`);
      continue;
    }
    if (!line.trim()) {
      flushParagraph();
      index += 1;
      continue;
    }
    if (/^\s*(?:---+|\*\*\*+|___+)\s*$/.test(line)) {
      flushParagraph();
      out.push('<hr>');
      index += 1;
      continue;
    }
    const heading = line.match(/^\s{0,3}(#{1,6})\s+(.+?)\s*#*\s*$/);
    if (heading) {
      flushParagraph();
      const level = heading[1].length <= 2 ? 3 : 4;
      out.push(`<h${level}>${inline(heading[2])}</h${level}>`);
      index += 1;
      continue;
    }
    const bullet = /^\s*[-*+]\s+(.*)$/.test(line);
    const ordered = /^\s*\d+[.)]\s+(.*)$/.test(line);
    if (bullet || ordered) {
      flushParagraph();
      const pattern = bullet ? /^\s*[-*+]\s+(.*)$/ : /^\s*\d+[.)]\s+(.*)$/;
      const tag = bullet ? 'ul' : 'ol';
      const items = [];
      while (index < lines.length) {
        const current = lines[index];
        const item = current.match(pattern);
        if (item) {
          items.push(item[1].trim());
          index += 1;
          continue;
        }
        if (/^\s+\S/.test(current) && items.length && !/^\s*```/.test(current)) {
          const next = current.trim();
          if (/^(?:[-*+]|\d+[.)])\s+/.test(next)) break;
          items[items.length - 1] += ` ${next}`;
          index += 1;
          continue;
        }
        break;
      }
      out.push(`<${tag}>${items.map((item) => `<li>${inline(item)}</li>`).join('')}</${tag}>`);
      continue;
    }
    if (/^\s*>\s?/.test(line)) {
      flushParagraph();
      const quote = [];
      while (index < lines.length && /^\s*>\s?/.test(lines[index])) {
        quote.push(lines[index].replace(/^\s*>\s?/, ''));
        index += 1;
      }
      out.push(`<blockquote><p>${inline(quote.join(' '))}</p></blockquote>`);
      continue;
    }
    paragraph.push(line.trim());
    index += 1;
  }
  flushParagraph();
  return out.join('\n');
}

function releaseAnchorId(tag) {
  const safe = tag.replace(/[^A-Za-z0-9_.-]+/g, '-').replace(/^-+|-+$/g, '');
  return `release-${safe || 'entry'}`;
}

export function renderRelease(release) {
  const id = releaseAnchorId(release.tag);
  const date = formatReleaseDate(release.published_at);
  const notes = renderMarkdownToHtml(release.body)
    || '<p class="changelog-release__empty">This release has no release notes.</p>';
  const noteLines = notes.split('\n').map((line) => `      ${line}`).join('\n');
  return [
    `<li class="changelog-release" id="${id}">`,
    `  <article class="changelog-release__item" aria-labelledby="${id}-title">`,
    '    <header class="changelog-release__head">',
    `      <h2 class="changelog-release__version" id="${id}-title"><a href="${escapeHtml(release.url)}">${escapeHtml(release.tag)}</a></h2>`,
    `      <p class="changelog-release__date"><time datetime="${escapeHtml(release.published_at)}">${escapeHtml(date)}</time></p>`,
    '    </header>',
    '    <div class="changelog-release__notes">',
    noteLines,
    '    </div>',
    '  </article>',
    '</li>',
  ].join('\n');
}

function assetSize(bytes) {
  const n = Number(bytes) || 0;
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${n} B`;
}

export function renderArchiveAssets(release) {
  const assets = normalizeAssets(release && release.assets);
  if (!assets.length) return '<p class="releases-archive__empty">No downloadable assets are published for this release.</p>';
  const rows = assets.map((asset) => {
    const sha = asset.sha256
      ? `SHA-256 <code>${escapeHtml(asset.sha256)}</code>`
      : 'SHA-256 not published';
    return `<li><a href="${escapeHtml(asset.url)}" rel="noopener noreferrer">${escapeHtml(asset.name)}</a> <span class="releases-archive__size">${escapeHtml(assetSize(asset.size))}</span> <span class="releases-archive__sha">${sha}</span></li>`;
  }).join('');
  return `<ul class="releases-archive__assets">${rows}</ul>`;
}

export function renderReleaseArchive(release) {
  const clean = normalizeRelease(release);
  if (!clean) return '';
  const id = releaseAnchorId(clean.tag);
  const date = formatReleaseDate(clean.published_at);
  const notes = renderMarkdownToHtml(clean.body) || '<p class="changelog-release__empty">This release has no release notes.</p>';
  return [
    `<li class="changelog-release" id="${id}">`,
    `  <article class="changelog-release__item" aria-labelledby="${id}-title">`,
    '    <header class="changelog-release__head">',
    `      <h2 class="changelog-release__version" id="${id}-title"><a href="${escapeHtml(clean.url)}">${escapeHtml(clean.tag)}</a></h2>`,
    `      <p class="changelog-release__date"><time datetime="${escapeHtml(clean.published_at)}">${escapeHtml(date)}</time></p>`,
    '    </header>',
    `    <div class="changelog-release__notes">${notes}</div>`,
    `    <div class="releases-archive__downloads"><h3>Downloads</h3>${renderArchiveAssets(clean)}</div>`,
    '  </article>',
    '</li>',
  ].join('\n');
}

export function renderReleasesArchive(releases) {
  return normalizeReleases(releases).map(renderReleaseArchive).join('\n');
}

export async function initReleasesArchive(doc = document, fetchImpl = globalThis.fetch) {
  const list = doc && typeof doc.getElementById === 'function' ? doc.getElementById('releases-list') : null;
  const status = doc && typeof doc.getElementById === 'function' ? doc.getElementById('releases-status') : null;
  if (!list) return { ok: false, releases: 0 };
  if (typeof fetchImpl !== 'function') {
    if (status) { status.hidden = false; status.innerHTML = `Could not load releases from GitHub. <a href="${RELEASES_URL}">Read them on GitHub.</a>`; }
    return { ok: false, releases: 0 };
  }
  try {
    const response = await fetchImpl('/api/releases', { headers: { Accept: 'application/json' }, cache: 'no-store' });
    if (!response || !response.ok) throw new Error('releases request failed');
    const data = await response.json();
    if (!data || data.ok !== true || !Array.isArray(data.releases)) throw new Error('bad releases answer');
    const releases = normalizeReleases(data.releases);
    if (!releases.length) throw new Error('no releases');
    list.innerHTML = renderReleasesArchive(releases);
    if (status) { status.hidden = true; status.textContent = ''; }
    return { ok: true, releases: releases.length };
  } catch (_) {
    if (status) {
      status.hidden = false;
      status.innerHTML = `Could not load the releases archive from GitHub right now. <a href="${RELEASES_URL}">Read the releases on GitHub.</a>`;
    }
    return { ok: false, releases: 0 };
  }
}

export function renderReleaseList(releases) {
  return normalizeReleases(releases).map(renderRelease).join('\n');
}

function failureMessage(hasSaved) {
  const link = `<a href="${RELEASES_URL}">Read them on GitHub.</a>`;
  return hasSaved
    ? `Could not load the latest releases from GitHub. Showing the releases saved with this page. ${link}`
    : `Could not load releases from GitHub. Try again later. ${link}`;
}

export async function initChangelog(doc = document, fetchImpl = globalThis.fetch) {
  const list = doc && typeof doc.getElementById === 'function' ? doc.getElementById('changelog-list') : null;
  const status = doc && typeof doc.getElementById === 'function' ? doc.getElementById('changelog-status') : null;
  if (!list) return { ok: false, releases: 0 };
  const hasSaved = () => Boolean(list.children && list.children.length);
  const fail = () => {
    if (status) {
      status.innerHTML = failureMessage(hasSaved());
      status.hidden = false;
    }
    if (typeof list.removeAttribute === 'function') list.removeAttribute('aria-busy');
    return { ok: false, releases: 0 };
  };
  if (typeof fetchImpl !== 'function') return fail();
  if (typeof list.setAttribute === 'function') list.setAttribute('aria-busy', 'true');
  try {
    const response = await fetchImpl('/api/releases', {
      headers: { Accept: 'application/json' },
      cache: 'no-store',
    });
    if (!response || !response.ok) throw new Error('releases request failed');
    const data = await response.json();
    if (!data || data.ok !== true || !Array.isArray(data.releases)) throw new Error('bad releases answer');
    const releases = normalizeReleases(data.releases);
    if (!releases.length) throw new Error('no releases');
    list.innerHTML = renderReleaseList(releases);
    if (status) {
      status.hidden = true;
      status.textContent = '';
    }
    if (typeof list.removeAttribute === 'function') list.removeAttribute('aria-busy');
    return { ok: true, releases: releases.length };
  } catch (_) {
    return fail();
  }
}

if (typeof document !== 'undefined') {
  const start = () => {
    const fetcher = typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : undefined;
    if (document.getElementById('releases-list')) initReleasesArchive(document, fetcher);
    else initChangelog(document, fetcher);
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();
}
