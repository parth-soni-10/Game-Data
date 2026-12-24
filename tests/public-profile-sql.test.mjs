// Checks the public profile, search and activity-count migration for the
// privacy, opt-in and permission rules.
// Run with: node --test tests/public-profile-sql.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const sql = readFileSync(new URL('../web/supabase/public-profile.sql', import.meta.url), 'utf8');
const lower = sql.toLowerCase();

function functionBody(start, end) {
  const from = lower.indexOf(start);
  assert.notEqual(from, -1, `missing ${start}`);
  const to = end ? lower.indexOf(end, from) : lower.length;
  assert.notEqual(to, -1, `missing ${end}`);
  return lower.slice(from, to);
}

const searchFn = functionBody(
  'create or replace function gamehours.public_search_players',
  'create or replace function gamehours.public_player_profile',
);
const profileFn = functionBody(
  'create or replace function gamehours.public_player_profile',
  'create or replace function gamehours.public_activity_counts',
);
const countsFn = functionBody('create or replace function gamehours.public_activity_counts');

test('a private profile returns zero rows and a public profile returns only real metrics', () => {
  assert.match(profileFn, /where p\.leaderboard_opt_in = true/);
  assert.match(
    profileFn,
    /returns table \(\s*display_name text,\s*total_seconds bigint,\s*session_count bigint,\s*top_games jsonb,\s*recent_activity jsonb,\s*play_days jsonb\s*\)/,
  );
  assert.equal((profileFn.match(/limit 5/g) || []).length, 2, 'top games and recent activity are both small lists');
  assert.match(profileFn, /coalesce\(sum\(s\.seconds\), 0\)::bigint/);
  assert.match(profileFn, /count\(s\.id\)::bigint/);
  assert.doesNotMatch(profileFn, /key_hash|username_locked|select \*|insert |update |delete /i);
  assert.match(profileFn, /to_char\(s\.started_at at time zone 'utc', 'yyyy-mm-dd'\) as date/);
  assert.match(profileFn, /interval '371 days'/);
  assert.match(profileFn, /as play_days/);
});

test('the profile function is dropped before create so a changed return column applies on a rerun', () => {
  const drop = lower.indexOf('drop function if exists gamehours.public_player_profile(text);');
  const create = lower.indexOf('create or replace function gamehours.public_player_profile');
  assert.notEqual(drop, -1, 'missing drop function for return type changes');
  assert.ok(drop < create, 'drop must come before create');
});

test('player search ranks public players and matches names as text, not wildcards', () => {
  assert.match(searchFn, /where p\.leaderboard_opt_in = true/);
  assert.match(searchFn, /row_number\(\) over \(order by seconds desc, name asc, id asc\)/);
  assert.match(searchFn, /position\(lower\(btrim\(p_query\)\) in lower\(name\)\) > 0/);
  assert.match(searchFn, /limit greatest\(1, least\(coalesce\(p_limit, 10\), 25\)\)/);
  assert.doesNotMatch(searchFn, /key_hash|select \*|insert |update |delete /i);
  assert.doesNotMatch(searchFn, /ilike|like /);
});

test('activity counts return only two numbers for the last 7 days and all accounts', () => {
  assert.match(countsFn, /returns table \(active_this_week bigint, total_accounts bigint\)/);
  assert.match(countsFn, /count\(distinct s\.profile_id\)::bigint/);
  assert.match(countsFn, /interval '7 days'/);
  assert.match(countsFn, /count\(\*\)::bigint from gamehours\.profiles/);
  assert.doesNotMatch(countsFn, /username|display_name|key_hash|profile_id::text/);
});

test('all three functions are security definer with a fixed search path and limited execute rights', () => {
  for (const fn of [
    ['public_search_players(text, integer)', 'public_search_players'],
    ['public_player_profile(text)', 'public_player_profile'],
    ['public_activity_counts()', 'public_activity_counts'],
  ]) {
    const [signature] = fn;
    assert.match(lower, new RegExp(`revoke all on function gamehours\\.${signature.replace(/[()]/g, '\\$&')} from public;`));
    assert.match(lower, new RegExp(`grant execute on function gamehours\\.${signature.replace(/[()]/g, '\\$&')} to anon, service_role;`));
  }
  assert.equal((lower.match(/security definer/g) || []).length, 3);
  assert.equal((lower.match(/set search_path = gamehours, pg_temp/g) || []).length, 3);
  assert.match(lower, /revoke all on all tables in schema gamehours from anon, authenticated;/);
  assert.doesNotMatch(lower, /grant [^;]*(?:select|insert|update|delete|all)[^;]* on (?:table )?gamehours\.[a-z_]+ to (?:anon|authenticated)/);
});
