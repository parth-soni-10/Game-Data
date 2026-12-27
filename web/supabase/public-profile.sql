-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Public profile, leaderboard search and site activity counts. Every function
-- checks leaderboard_opt_in = true for profile and player data, so a private
-- profile returns no rows and no stats. The counts return two numbers only.
-- Safe to run again.

-- Search public (opted-in) players by name. The rank is the all-time rank
-- across public players with play time, so a match shows real context. Only
-- the name, rank and total seconds are returned. The limit is clamped to 25.
create or replace function gamehours.public_search_players(p_query text, p_limit integer default 10)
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
  ),
  ranked as (
    select
      row_number() over (order by seconds desc, name asc, id asc) as rank_no,
      name,
      seconds
    from totals
    where seconds > 0
  )
  select
    rank_no,
    name as username,
    seconds
  from ranked
  where nullif(btrim(coalesce(p_query, '')), '') is not null
    and position(lower(btrim(p_query)) in lower(name)) > 0
  order by rank_no
  limit greatest(1, least(coalesce(p_limit, 10), 25));
$$;

-- One public profile by display name (username or neutral Player-xxxxxx name).
-- A private profile, an unknown name and a missing name all return zero rows,
-- so no stats leave the database. Only the rows for the matched public profile
-- are read: total play time, session count, the top five games by hours and
-- the five most recent sessions, plus one play total per day for the last
-- year (the play-day heatmap). No key hash, profile id or other profile is
-- returned.
-- PostgreSQL cannot change a function's return type with CREATE OR REPLACE,
-- so drop the old function first. This makes a rerun apply the play_days
-- column. The grants below are set again after the create.
drop function if exists gamehours.public_player_profile(text);
create or replace function gamehours.public_player_profile(p_name text)
returns table (
  display_name text,
  total_seconds bigint,
  session_count bigint,
  top_games jsonb,
  recent_activity jsonb,
  play_days jsonb
)
language sql
stable
security definer
set search_path = gamehours, pg_temp
as $$
  with target as (
    select
      p.id,
      coalesce(
        nullif(btrim(p.username), ''),
        'Player-' || left(replace(p.id::text, '-', ''), 6)
      ) as name
    from gamehours.profiles p
    where p.leaderboard_opt_in = true
      and lower(
        coalesce(
          nullif(btrim(p.username), ''),
          'Player-' || left(replace(p.id::text, '-', ''), 6)
        )
      ) = lower(btrim(coalesce(p_name, '')))
    limit 1
  ),
  totals as (
    select
      coalesce(sum(s.seconds), 0)::bigint as seconds,
      count(s.id)::bigint as sessions
    from target t
    left join gamehours.sessions s on s.profile_id = t.id
  ),
  top_games as (
    select
      g.name,
      sum(s.seconds)::bigint as seconds,
      min(g.name) as sort_name
    from target t
    join gamehours.games g on g.profile_id = t.id
    join gamehours.sessions s on s.game_id = g.id and s.profile_id = g.profile_id
    group by g.id, g.name
    having sum(s.seconds) > 0
    order by seconds desc, sort_name asc
    limit 5
  ),
  recent as (
    select
      coalesce(g.name, 'Removed game') as game,
      s.started_at,
      s.seconds
    from target t
    join gamehours.sessions s on s.profile_id = t.id
    left join gamehours.games g on g.id = s.game_id and g.profile_id = t.id
    where s.seconds > 0
    order by s.started_at desc, s.id desc
    limit 5
  ),
  play_days as (
    select
      to_char(s.started_at at time zone 'UTC', 'YYYY-MM-DD') as date,
      sum(s.seconds)::bigint as seconds
    from target t
    join gamehours.sessions s on s.profile_id = t.id
    where s.seconds > 0
      and s.started_at >= now() - interval '371 days'
    group by 1
  )
  select
    t.name as display_name,
    (select seconds from totals) as total_seconds,
    (select sessions from totals) as session_count,
    coalesce(
      (
        select jsonb_agg(
          jsonb_build_object('name', name, 'seconds', seconds)
          order by seconds desc, sort_name asc
        )
        from top_games
      ),
      '[]'::jsonb
    ) as top_games,
    coalesce(
      (
        select jsonb_agg(
          jsonb_build_object('game', game, 'startedAt', started_at, 'seconds', seconds)
          order by started_at desc
        )
        from recent
      ),
      '[]'::jsonb
    ) as recent_activity,
    coalesce(
      (
        select jsonb_agg(
          jsonb_build_object('date', date, 'seconds', seconds)
          order by date asc
        )
        from play_days
      ),
      '[]'::jsonb
    ) as play_days
  from target t;
$$;

-- Two site-wide counts only: accounts with at least one session in the last
-- 7 days, and the total number of accounts. No names or ids are returned.
create or replace function gamehours.public_activity_counts()
returns table (active_this_week bigint, total_accounts bigint)
language sql
stable
security definer
set search_path = gamehours, pg_temp
as $$
  select
    (
      select count(distinct s.profile_id)::bigint
      from gamehours.sessions s
      join gamehours.profiles p on p.id = s.profile_id
      where s.started_at >= now() - interval '7 days'
    ) as active_this_week,
    (select count(*)::bigint from gamehours.profiles) as total_accounts;
$$;

-- Public read only through these functions. Anonymous visitors cannot read or
-- write any table.
revoke all on function gamehours.public_search_players(text, integer) from public;
revoke all on function gamehours.public_player_profile(text) from public;
revoke all on function gamehours.public_activity_counts() from public;
grant execute on function gamehours.public_search_players(text, integer) to anon, service_role;
grant execute on function gamehours.public_player_profile(text) to anon, service_role;
grant execute on function gamehours.public_activity_counts() to anon, service_role;
grant usage on schema gamehours to anon;

revoke all on all tables in schema gamehours from anon, authenticated;
revoke all on all sequences in schema gamehours from anon, authenticated;
