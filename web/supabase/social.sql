-- Run once in the Supabase SQL editor for the Game Hours project.
-- Per-section profile privacy for public profiles.
-- Safe to run again. Uses CREATE TABLE IF NOT EXISTS only (no column alters).
-- Until this runs, /api/social degrades to honest empty defaults.

create table if not exists gamehours.profile_privacy (
  profile_id uuid primary key references gamehours.profiles(id) on delete cascade,
  show_hours boolean not null default true,
  show_library boolean not null default true,
  show_wrapped boolean not null default true,
  show_achievements boolean not null default true,
  updated_at timestamptz not null default now()
);

-- Public profile read: same columns and signature as before, but now respects
-- the per-section privacy flags. Hours off hides totals, session count and
-- play days; wrapped off hides play days; library off hides top games and
-- recent activity. A private profile still returns zero rows. The public
-- profile API does not expose achievements, so that flag is enforced by the
-- API where achievements are read.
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
  flags as (
    select
      coalesce(pp.show_hours, true) as show_hours,
      coalesce(pp.show_library, true) as show_library,
      coalesce(pp.show_wrapped, true) as show_wrapped
    from target t
    left join gamehours.profile_privacy pp on pp.profile_id = t.id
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
    case when (select show_hours from flags)
      then (select seconds from totals) else 0 end as total_seconds,
    case when (select show_hours from flags)
      then (select sessions from totals) else 0 end as session_count,
    case when (select show_library from flags) then
      coalesce(
        (
          select jsonb_agg(
            jsonb_build_object('name', name, 'seconds', seconds)
            order by seconds desc, sort_name asc
          )
          from top_games
        ),
        '[]'::jsonb
      )
    else '[]'::jsonb end as top_games,
    case when (select show_library from flags) then
      coalesce(
        (
          select jsonb_agg(
            jsonb_build_object('game', game, 'startedAt', started_at, 'seconds', seconds)
            order by started_at desc
          )
          from recent
        ),
        '[]'::jsonb
      )
    else '[]'::jsonb end as recent_activity,
    case when (select show_hours from flags) and (select show_wrapped from flags) then
      coalesce(
        (
          select jsonb_agg(
            jsonb_build_object('date', date, 'seconds', seconds)
            order by date asc
          )
          from play_days
        ),
        '[]'::jsonb
      )
    else '[]'::jsonb end as play_days
  from target t;
$$;

revoke all on function gamehours.public_player_profile(text) from public;
grant execute on function gamehours.public_player_profile(text) to anon, service_role;
