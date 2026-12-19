-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Give every "this is not a game" rule a stable rule_key: executable name plus
-- path pattern for app rules, or the normalised display name for name-only
-- rules. The key is the conflict target, so two name-only rules for different
-- apps no longer overwrite each other. Safe to run again.
--
-- The plain ALTER TABLE below is what scripts/check-supabase-schema.mjs reads,
-- so the web deploy now requires ignored_apps.rule_key. This migration is
-- already applied on the live database.

alter table gamehours.ignored_apps add column if not exists rule_key text not null default '';

do $$
declare
  pk_name text;
begin
  execute format(
    'alter table gamehours.%I add column if not exists rule_key text not null default %L',
    'ignored_apps',
    ''
  );

  update gamehours.ignored_apps
  set rule_key = case
    when coalesce(exe, '') <> '' or coalesce(path_pattern, '') <> ''
      then 'app:' || lower(coalesce(exe, '')) || chr(31) || lower(coalesce(path_pattern, ''))
    else 'name:' || btrim(regexp_replace(lower(coalesce(name, '')), '[^a-z0-9+#]+', ' ', 'g'))
  end
  where rule_key = '';

  select conname into pk_name
  from pg_constraint
  where conrelid = 'gamehours.ignored_apps'::regclass and contype = 'p';
  if pk_name is not null then
    execute format('alter table gamehours.ignored_apps drop constraint %I', pk_name);
  end if;
  execute format(
    'alter table gamehours.%I add primary key (profile_id, rule_key)',
    'ignored_apps'
  );
end
$$;
