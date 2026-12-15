-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- The download counter uses its own table, gamehours.downloads, plus one function
-- that adds a download for today and returns the total across all days.

create table if not exists gamehours.downloads (
  day date primary key,
  count integer not null default 0
);

alter table gamehours.downloads enable row level security;

grant usage on schema gamehours to service_role;
grant select, insert, update on gamehours.downloads to service_role;

create or replace function gamehours.bump_download()
returns bigint
language sql
security definer
set search_path = gamehours, pg_temp
as $$
  with bumped as (
    insert into gamehours.downloads (day, count)
    values ((now() at time zone 'utc')::date, 1)
    on conflict (day) do update set count = gamehours.downloads.count + 1
  )
  select coalesce(sum(count), 0)::bigint from gamehours.downloads;
$$;

revoke all on function gamehours.bump_download() from public;
grant execute on function gamehours.bump_download() to service_role;
