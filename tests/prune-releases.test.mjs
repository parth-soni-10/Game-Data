// Tests for scripts/prune-releases.mjs: it keeps the newest five releases plus
// protected site and what's-new builds, never deletes the release just made,
// the build the site points to or drafts, and deletes older releases with
// their assets. Run with: node --test tests/prune-releases.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { pruneReleases } from '../scripts/prune-releases.mjs';

function release(id, day, extra = {}) {
  return {
    id,
    tag_name: `v2.12.0-build.${id}`,
    draft: false,
    published_at: `2026-12-${String(day).padStart(2, '0')}T00:00:00Z`,
    assets: [{ size: 1024 * 1024 }, { size: 512 * 1024 }],
    ...extra,
  };
}

function fakeGitHub(releases, options = {}) {
  const deletes = [];
  const fetchImpl = async (url, init = {}) => {
    const target = new URL(url);
    if ((init.method || 'GET') === 'DELETE') {
      const id = Number(target.pathname.split('/').pop());
      deletes.push(id);
      if (options.failDelete === id) return new Response('', { status: 500 });
      return new Response(null, { status: 204 });
    }
    if (target.searchParams.get('page') !== '1') {
      return new Response(JSON.stringify([]), { status: 200 });
    }
    return new Response(JSON.stringify(releases), { status: 200 });
  };
  return { fetchImpl, deletes };
}

const quiet = () => {};

test('keeps the newest 5 releases by default and deletes older ones', async () => {
  const all = [1, 2, 3, 4, 5, 6, 7].map((id) => release(id, id));
  const { fetchImpl, deletes } = fakeGitHub(all);
  const result = await pruneReleases({ repo: 'o/r', token: 't', fetchImpl, log: quiet });
  assert.deepEqual(result.kept.map((r) => r.id), [7, 6, 5, 4, 3]);
  assert.deepEqual(result.removed.map((r) => r.id), [2, 1]);
  assert.deepEqual(deletes.sort(), [1, 2]);
  assert.equal(result.assetsRemoved, 4);
  assert.equal(result.bytesFreed, 3 * 1024 * 1024);
});

test('keeps the protected site and what\'s-new builds plus the newest five', async () => {
  const all = [1, 2, 3, 4, 5, 6, 7, 8].map((id) => release(id, id));
  const { fetchImpl, deletes } = fakeGitHub(all);
  const result = await pruneReleases({
    repo: 'o/r',
    token: 't',
    protectTag: 'v2.12.0-build.8',
    protectTags: ['v2.12.0-build.2', 'v2.12.0-build.7'],
    fetchImpl,
    log: quiet,
  });
  assert.deepEqual(result.kept.map((r) => r.id).sort((a, b) => a - b), [2, 4, 5, 6, 7, 8]);
  assert.deepEqual(result.removed.map((r) => r.id).sort((a, b) => a - b), [1, 3]);
  assert.deepEqual(deletes.sort(), [1, 3]);
});

test('never deletes the protected current release, even if it is old', async () => {
  const all = [release(1, 1), release(2, 2), release(3, 3), release(4, 4), release(5, 5)];
  const { fetchImpl, deletes } = fakeGitHub(all);
  const result = await pruneReleases({
    repo: 'o/r',
    token: 't',
    keep: 3,
    protectTag: 'v2.12.0-build.1',
    fetchImpl,
    log: quiet,
  });
  assert.deepEqual(result.kept.map((r) => r.id).sort(), [1, 3, 4, 5]);
  assert.deepEqual(deletes, [2]);
});

test('leaves draft releases alone and does not count them as kept', async () => {
  const all = [release(1, 1), release(2, 2), release(3, 3), release(4, 4), release(9, 9, { draft: true })];
  const { fetchImpl, deletes } = fakeGitHub(all);
  const result = await pruneReleases({ repo: 'o/r', token: 't', keep: 3, fetchImpl, log: quiet });
  assert.deepEqual(result.kept.map((r) => r.id), [4, 3, 2]);
  assert.deepEqual(deletes, [1]);
});

test('dry run deletes nothing', async () => {
  const all = [release(1, 1), release(2, 2), release(3, 3), release(4, 4)];
  const { fetchImpl, deletes } = fakeGitHub(all);
  const result = await pruneReleases({ repo: 'o/r', token: 't', keep: 3, dryRun: true, fetchImpl, log: quiet });
  assert.equal(result.removed.length, 1);
  assert.deepEqual(deletes, []);
});

test('a failed delete stops the run', async () => {
  const all = [release(1, 1), release(2, 2), release(3, 3), release(4, 4)];
  const { fetchImpl, deletes } = fakeGitHub(all, { failDelete: 1 });
  await assert.rejects(
    pruneReleases({ repo: 'o/r', token: 't', keep: 3, fetchImpl, log: quiet }),
    /Delete v2\.12\.0-build\.1 failed: HTTP 500/,
  );
  assert.deepEqual(deletes, [1]);
});
