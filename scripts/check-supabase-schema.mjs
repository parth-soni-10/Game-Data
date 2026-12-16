#!/usr/bin/env node
// Check that the live Supabase database has the columns added by the SQL
// migrations in web/supabase/. Run by the web deploy workflow before deploy.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY from the environment. It reads
// columns from the migration files, so a new ALTER TABLE ... ADD COLUMN is
// checked without editing this script.

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const SCHEMA = 'gamehours';
const SQL_DIR = fileURLToPath(new URL('../web/supabase/', import.meta.url));

export function expectedColumns(sqlDir = SQL_DIR) {
  const columns = new Map();
  for (const file of readdirSync(sqlDir).filter((name) => name.endsWith('.sql')).sort()) {
    const sql = readFileSync(join(sqlDir, file), 'utf8');
    const re = /alter\s+table\s+(?:if\s+exists\s+)?gamehours\.([a-z_][a-z0-9_]*)\s+add\s+column\s+(?:if\s+not\s+exists\s+)?([a-z_][a-z0-9_]*)/gi;
    for (const match of sql.matchAll(re)) {
      const table = match[1].toLowerCase();
      const column = match[2].toLowerCase();
      const key = `${table}.${column}`;
      if (!columns.has(key)) columns.set(key, { table, column, file });
    }
  }
  return [...columns.values()];
}

function restHeaders(env) {
  const key = String(env.SUPABASE_SERVICE_KEY || '').trim();
  return {
    apikey: key,
    authorization: `Bearer ${key}`,
    accept: 'application/json',
    'accept-profile': SCHEMA,
  };
}

async function probeColumn(env, table, column, fetchImpl) {
  const base = String(env.SUPABASE_URL || '').trim().replace(/\/+$/, '');
  const url = `${base}/rest/v1/${table}?select=${encodeURIComponent(column)}&limit=0`;
  let res;
  try {
    res = await fetchImpl(url, { headers: restHeaders(env) });
  } catch (err) {
    throw new Error(`could not reach ${base}: ${err.message}`);
  }
  if (res.ok) return true;
  if (res.status === 400 || res.status === 404) return false;
  let detail = '';
  try {
    const body = await res.json();
    detail = body.message || body.error || '';
  } catch (_) {
    // Keep the status code when the answer is not JSON.
  }
  throw new Error(
    `HTTP ${res.status}${detail ? `: ${detail}` : ''} while checking gamehours.${table}.${column}. Check SUPABASE_URL and SUPABASE_SERVICE_KEY.`,
  );
}

export async function checkSchema(env, fetchImpl = fetch, sqlDir = SQL_DIR) {
  const supabaseUrl = String(env.SUPABASE_URL || '').trim();
  const serviceKey = String(env.SUPABASE_SERVICE_KEY || '').trim();
  if (!supabaseUrl || !serviceKey) {
    throw new Error('SUPABASE_URL and SUPABASE_SERVICE_KEY are required to check the live database schema.');
  }
  const expected = expectedColumns(sqlDir);
  const missing = [];
  for (const item of expected) {
    const found = await probeColumn(env, item.table, item.column, fetchImpl);
    if (!found) missing.push(item);
  }
  return missing;
}

export function formatMissing(missing) {
  const lines = missing.map(
    (item) => `  - gamehours.${item.table}.${item.column}: run web/supabase/${item.file}`,
  );
  return [
    'The live Supabase database is missing columns the web app expects:',
    ...lines,
    'Run each named migration file in the Supabase SQL editor, then deploy again.',
  ].join('\n');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  let code = 0;
  try {
    const missing = await checkSchema(process.env);
    if (missing.length > 0) {
      console.error(formatMissing(missing));
      code = 1;
    } else {
      console.log(`Supabase schema check passed: ${expectedColumns().length} migration columns found.`);
    }
  } catch (err) {
    console.error(`Supabase schema check failed: ${err.message}`);
    code = 1;
  }
  process.exitCode = code;
}
