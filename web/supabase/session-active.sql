-- Run once in the Supabase SQL editor for the Game Hours project.
-- Active input seconds per session, stored next to the recorded session time.
-- Uses CREATE TABLE IF NOT EXISTS only (no column alters), so the deploy
-- schema gate stays green. Until this runs, uploads skip the write and the
-- dashboard shows an honest "not recorded yet" note.

create table if not exists gamehours.session_active (
  session_id uuid primary key references gamehours.sessions(id) on delete cascade,
  profile_id uuid not null,
  active_seconds integer not null check (active_seconds >= 0),
  updated_at timestamptz not null default now()
);

create index if not exists session_active_profile_idx on gamehours.session_active (profile_id);

grant select, insert, update, delete on gamehours.session_active to service_role;
revoke all on gamehours.session_active from anon, authenticated;
