-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Global leaderboard: opt-in flag and one unique username per profile, plus
-- two read-only public functions that return only opted-in totals.
-- Nothing here exposes sessions, key hashes or other profiles' details.
-- Safe to run again.

alter table gamehours.profiles add column if not exists leaderboard_opt_in boolean not null default false;
alter table gamehours.profiles add column if not exists username text;
alter table gamehours.profiles add column if not exists username_key text
  generated always as (lower(btrim(username))) stored;
-- A username cannot be changed for 15 days after it is set. The account API
-- writes this timestamp and rejects changes while it is in the future.
alter table gamehours.profiles add column if not exists username_locked_until timestamptz;

do $$
begin
  if not exists (
    select 1 from pg_constraint where conname = 'profiles_username_format'
  ) then
    alter table gamehours.profiles
      add constraint profiles_username_format check (
        username is null or (
          username = btrim(username)
          and char_length(username) between 3 and 20
          and username ~ '^[A-Za-z0-9_]+$'
          and lower(username) not in (
            'admin', 'administrator', 'moderator', 'mod', 'official',
            'support', 'staff', 'system', 'owner', 'root', 'gamehours',
            'null', 'undefined', 'anonymous'
          )
        )
      );
  end if;

  if not exists (
    select 1 from pg_constraint where conname = 'profiles_username_key_key'
  ) then
    alter table gamehours.profiles
      add constraint profiles_username_key_key unique (username_key);
  end if;
end $$;

-- The account API reads and updates the opt-in flag and username.
grant select, insert, update on gamehours.profiles to service_role;

-- Top players by total play time, all time. Only opted-in accounts appear.
-- The username falls back to a neutral Player-xxxxxx name. The limit is
-- clamped to 100 rows. No key hash, profile id or session row is returned.
create or replace function gamehours.public_leaderboard_players(p_limit integer default 50)
returns table (rank_no bigint, username text, seconds bigint)
language sql
stable
security definer
set search_path = gamehours, pg_temp
as $$
  with totals as (
    select
      p.id,
      coalesce(
        nullif(btrim(p.username), ''),
        'Player-' || left(replace(p.id::text, '-', ''), 6)
      ) as name,
      coalesce(sum(s.seconds), 0)::bigint as seconds
    from gamehours.profiles p
    left join gamehours.sessions s on s.profile_id = p.id
    where p.leaderboard_opt_in = true
    group by p.id, p.username
  )
  select
    row_number() over (order by seconds desc, name asc, id asc) as rank_no,
    name as username,
    seconds
  from totals
  where seconds > 0
  order by seconds desc, name asc, id asc
  limit greatest(1, least(coalesce(p_limit, 50), 100));
$$;

-- Top games by total play time across opted-in accounts, all time. Game names
-- are combined without regard to letter case. The limit is clamped to 100.
create or replace function gamehours.public_leaderboard_games(p_limit integer default 50)
returns table (rank_no bigint, name text, seconds bigint)
language sql
stable
security definer
set search_path = gamehours, pg_temp
as $$
  with totals as (
    select
      lower(btrim(g.name)) as name_key,
      min(btrim(g.name)) as name,
      coalesce(sum(s.seconds), 0)::bigint as seconds
    from gamehours.games g
    join gamehours.sessions s on s.game_id = g.id and s.profile_id = g.profile_id
    join gamehours.profiles p on p.id = g.profile_id
    where p.leaderboard_opt_in = true
    group by lower(btrim(g.name))
  )
  select
    row_number() over (order by seconds desc, name asc) as rank_no,
    name,
    seconds
  from totals
  where seconds > 0
  order by seconds desc, name asc
  limit greatest(1, least(coalesce(p_limit, 50), 100));
$$;

-- Public read only through these two functions. Anonymous visitors can call
-- them with a limited row count and cannot read or write any table.
revoke all on function gamehours.public_leaderboard_players(integer) from public;
revoke all on function gamehours.public_leaderboard_games(integer) from public;
grant execute on function gamehours.public_leaderboard_players(integer) to anon, service_role;
grant execute on function gamehours.public_leaderboard_games(integer) to anon, service_role;
grant usage on schema gamehours to anon;

revoke all on all tables in schema gamehours from anon, authenticated;
revoke all on all sequences in schema gamehours from anon, authenticated;
