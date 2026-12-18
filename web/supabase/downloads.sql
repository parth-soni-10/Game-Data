-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- The download counter uses its own table, gamehours.downloads, plus one function
-- that adds a download for today and returns the total across all days.
-- It counts button clicks only; installs and keys never touch it.
--
-- Service role grants: the web Functions read the four app tables. The laptop
-- upload (/api/upload) also creates profiles, devices and games, updates a
-- device's last-seen time and upserts sessions. It deletes a session only when
-- the laptop deleted it, and deletes a game only for Delete from library. The
-- ignored_apps table and the games.exe / games.path_pattern columns are in
-- ignored-apps.sql. Run this file to add those grants to the live database;
-- it grants nothing on downloads beyond select, insert and update.

create table if not exists gamehours.downloads (
  day date primary key,
  count integer not null default 0
);

alter table gamehours.downloads enable row level security;

grant usage on schema gamehours to service_role;

-- The download counter adds and updates one row per UTC day.
grant select, insert, update on gamehours.downloads to service_role;

-- The web Functions and the laptop upload use the service role.
grant select, insert on gamehours.profiles to service_role;
grant select, insert, update on gamehours.devices to service_role;
grant select, insert, update, delete on gamehours.games to service_role;
grant select, insert, update, delete on gamehours.sessions to service_role;

alter table gamehours.games add column if not exists exe text;
alter table gamehours.games add column if not exists path_pattern text;

create table if not exists gamehours.ignored_apps (
  profile_id uuid not null references gamehours.profiles(id) on delete cascade,
  exe text not null default '',
  path_pattern text not null default '',
  name text not null default '',
  deleted boolean not null default false,
  updated bigint not null default 0,
  primary key (profile_id, exe, path_pattern)
);
alter table gamehours.ignored_apps enable row level security;
grant select, insert, update, delete on gamehours.ignored_apps to service_role;

create or replace function gamehours.bump_download()
returns bigint
language plpgsql
security definer
set search_path = gamehours, pg_temp
as $$
declare
  total bigint;
begin
  insert into gamehours.downloads (day, count)
  values ((now() at time zone 'utc')::date, 1)
  on conflict (day) do update set count = gamehours.downloads.count + 1;

  -- A separate statement sees the insert or update above. A single SQL
  -- statement with a data-modifying CTE sees the snapshot from before it, so
  -- it returned the old total.
  select coalesce(sum(count), 0)::bigint into total
  from gamehours.downloads;

  return total;
end;
$$;

revoke all on function gamehours.bump_download() from public;
grant execute on function gamehours.bump_download() to service_role;

-- One number for GET /api/downloads, so a visit does not read every day row.
create or replace function gamehours.download_total()
returns bigint
language sql
stable
security definer
set search_path = gamehours, pg_temp
as $$
  select coalesce(sum(count), 0)::bigint from gamehours.downloads;
$$;

revoke all on function gamehours.download_total() from public;
grant execute on function gamehours.download_total() to service_role;
