-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Public roadmap votes: anonymous integer totals only, one row per roadmap
-- item. No account, key, email or address is stored. Safe to run again.
-- Until this runs, /api/roadmap returns available: false and the page shows an
-- honest note instead of counts.

create table if not exists gamehours.roadmap_votes (
  item text primary key,
  votes integer not null default 0,
  updated_at timestamptz not null default now()
);

create or replace function gamehours.roadmap_vote(p_item text)
returns integer
language plpgsql
security definer
set search_path = gamehours, pg_temp
as $$
declare
  next_votes integer;
begin
  if p_item is null or length(btrim(p_item)) = 0 or length(p_item) > 64 then
    raise exception 'unknown_item';
  end if;
  insert into gamehours.roadmap_votes (item, votes, updated_at)
  values (btrim(p_item), 1, now())
  on conflict (item) do update
    set votes = gamehours.roadmap_votes.votes + 1,
        updated_at = now()
  returning votes into next_votes;
  return next_votes;
end;
$$;

revoke all on gamehours.roadmap_votes from public, anon, authenticated;
revoke all on function gamehours.roadmap_vote(text) from public;
grant select, insert, update on gamehours.roadmap_votes to service_role;
grant execute on function gamehours.roadmap_vote(text) to service_role;
grant usage on schema gamehours to service_role;
