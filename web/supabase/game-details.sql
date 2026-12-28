-- Run once in the Supabase SQL editor for the Game Hours project.
-- Per-game backlog status, dates and half-star review shown on the dashboard.
-- Uses CREATE TABLE IF NOT EXISTS only (no column alters), so the deploy
-- schema gate stays green. Until this runs, uploads skip the write and the
-- dashboard simply shows no status or review.

create table if not exists gamehours.game_details (
  profile_id uuid not null references gamehours.profiles(id) on delete cascade,
  game_id uuid not null references gamehours.games(id) on delete cascade,
  status text not null default '',
  started_on date,
  finished_on date,
  half_stars smallint not null default 0 check (half_stars >= 0 and half_stars <= 10),
  verdict text not null default '',
  notes text not null default '',
  updated_at timestamptz not null default now(),
  primary key (profile_id, game_id)
);

create index if not exists game_details_profile_idx on gamehours.game_details (profile_id);

grant select, insert, update, delete on gamehours.game_details to service_role;
revoke all on gamehours.game_details from anon, authenticated;
