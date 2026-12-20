// Checks the leaderboard migration for the privacy, opt-in and permission
// rules. The live database was also checked after applying the migration.
// Run with: node --test tests/leaderboard-sql.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validateUsername } from '../web/functions/api/account.js';

const sql = readFileSync(new URL('../web/supabase/leaderboard.sql', import.meta.url), 'utf8');
const lower = sql.toLowerCase();
const functions = lower.slice(lower.indexOf('create or replace function'));

test('the opt-in column defaults to false and the username has a unique generated key', () => {
  assert.match(sql, /alter table gamehours\.profiles add column if not exists leaderboard_opt_in boolean not null default false;/);
  assert.match(sql, /add column if not exists username text;/);
  assert.match(sql, /add column if not exists username_locked_until timestamptz;/);
  assert.match(sql, /username_key text\s+generated always as \(lower\(btrim\(username\)\)\) stored;/);
  assert.match(sql, /profiles_username_key_key unique \(username_key\)/);
  assert.match(sql, /char_length\(username\) between 3 and 20/);
  assert.match(sql, /username ~ '\^\[A-Za-z0-9_\]\+\$'/);
  assert.match(sql, /username = btrim\(username\)/);
});

test('every reserved username blocked in the web validator is blocked by the database check', () => {
  const reserved = [
    'admin', 'administrator', 'moderator', 'mod', 'official', 'support',
    'staff', 'system', 'owner', 'root', 'gamehours', 'null', 'undefined', 'anonymous',
  ];
  const check = sql.slice(sql.indexOf('add constraint profiles_username_format'), sql.indexOf('profiles_username_key_key'));
  for (const name of reserved) {
    assert.ok(check.includes(`'${name}'`), `reserved name missing from SQL: ${name}`);
    assert.equal(validateUsername(name).error, 'reserved_username', name);
    assert.equal(validateUsername(name.toUpperCase()).error, 'reserved_username', name);
  }
  assert.doesNotMatch(check, /'player'/);
});

test('public functions return only opted-in totals, with a clamped row limit', () => {
  assert.equal((functions.match(/security definer/g) || []).length, 2);
  assert.equal((functions.match(/where p\.leaderboard_opt_in = true/g) || []).length, 2);
  assert.equal((functions.match(/limit greatest\(1, least\(coalesce\(p_limit, 50\), 100\)\)/g) || []).length, 2);
  assert.equal((functions.match(/where seconds > 0/g) || []).length, 2);
  assert.doesNotMatch(functions, /key_hash|select \*|insert |update |delete /i);
  assert.match(sql, /returns table \(rank_no bigint, username text, seconds bigint\)/);
  assert.match(sql, /returns table \(rank_no bigint, name text, seconds bigint\)/);
});

test('anonymous visitors can run only the two public functions, never read or write a table', () => {
  for (const fn of ['public_leaderboard_players', 'public_leaderboard_games']) {
    assert.match(sql, new RegExp(`revoke all on function gamehours\\.${fn}\\(integer\\) from public;`));
    assert.match(sql, new RegExp(`grant execute on function gamehours\\.${fn}\\(integer\\) to anon, service_role;`));
  }
  assert.match(sql, /grant usage on schema gamehours to anon;/);
  assert.match(sql, /revoke all on all tables in schema gamehours from anon, authenticated;/);
  assert.match(sql, /revoke all on all sequences in schema gamehours from anon, authenticated;/);
  assert.doesNotMatch(lower, /grant [^;]*(?:select|insert|update|delete|all)[^;]* on (?:table )?gamehours\.[a-z_]+ to (?:anon|authenticated)/);
  assert.doesNotMatch(lower, /to anon[^;]*;[\s\S]*?grant execute on function gamehours\.public_leaderboard_(?:players|games)\(integer\) to authenticated/);
  assert.match(lower, /grant select, insert, update on gamehours\.profiles to service_role;/);
});
