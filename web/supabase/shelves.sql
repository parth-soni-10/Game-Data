-- Run once in the Supabase SQL editor for the Game Hours project.
-- Stores the custom shelves and tier list uploaded from the desktop app.
-- Uses CREATE TABLE IF NOT EXISTS only (no column alters).

create table if not exists gamehours.profile_layout (
  profile_id uuid primary key references gamehours.profiles(id) on delete cascade,
  shelves jsonb not null default '[]'::jsonb,
  tiers jsonb not null default '{}'::jsonb,
  updated_at timestamptz not null default now()
);

grant select, insert, update, delete on gamehours.profile_layout to service_role;
revoke all on gamehours.profile_layout from anon, authenticated;
