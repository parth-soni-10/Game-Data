-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Leaderboard filters for one week and one month, next to the all-time
-- functions in leaderboard.sql. Only opted-in players count, and only the
-- rank, public name and total seconds are returned. Safe to run again.

create or replace function gamehours.public_leaderboard_players_period(p_limit integer default 50, p_period text default 'all')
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
      and s.started_at >= case lower(coalesce(p_period, 'all'))
        when 'week' then now() - interval '7 days'
        when 'month' then now() - interval '30 days'
        else '-infinity'::timestamptz
      end
    where p.leaderboard_opt_in = true
    group by p.id, p.username
  )
  select
    row_number() over (order by seconds desc, name asc, id asc) as rank_no,
    name as username,
    seconds
  from totals
  where seconds > 0
  order by seconds desc, name asc
  limit greatest(1, least(coalesce(p_limit, 50), 100));
$$;

create or replace function gamehours.public_leaderboard_games_period(p_limit integer default 50, p_period text default 'all')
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
      and s.started_at >= case lower(coalesce(p_period, 'all'))
        when 'week' then now() - interval '7 days'
        when 'month' then now() - interval '30 days'
        else '-infinity'::timestamptz
      end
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

revoke all on function gamehours.public_leaderboard_players_period(integer, text) from public;
revoke all on function gamehours.public_leaderboard_games_period(integer, text) from public;
grant execute on function gamehours.public_leaderboard_players_period(integer, text) to anon, service_role;
grant execute on function gamehours.public_leaderboard_games_period(integer, text) to anon, service_role;
revoke all on all tables in schema gamehours from anon, authenticated;
