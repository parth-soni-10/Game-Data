-- Run once in the Supabase SQL editor for the Game Hours project.
-- These are optional additions. Existing rows keep their values and become
-- unrated, not finished, untagged games without posters.
--
-- Poster URLs come from IGDB's image CDN, or from a small data URL when the
-- player uploads their own poster. Entry fields belong to one session.

alter table gamehours.games add column if not exists poster_url text;
alter table gamehours.games add column if not exists artwork_url text;
alter table gamehours.games add column if not exists igdb_id bigint;

alter table gamehours.sessions add column if not exists rating smallint;
alter table gamehours.sessions add column if not exists moods jsonb not null default '[]'::jsonb;
alter table gamehours.sessions add column if not exists finished boolean not null default false;

do $$
begin
  if not exists (
    select 1 from pg_constraint where conname = 'sessions_rating_range'
  ) then
    alter table gamehours.sessions
      add constraint sessions_rating_range check (rating is null or (rating >= 1 and rating <= 5));
  end if;
end $$;

-- The laptop upload inserts games and updates their chosen poster metadata.
grant select, insert, update on gamehours.games to service_role;
grant select, insert, update, delete on gamehours.sessions to service_role;
