-- Run once in the Supabase SQL editor for the Game Hours project.
-- Manual session logging from the website and phone. Off until the account
-- explicitly opts in. Uses CREATE TABLE IF NOT EXISTS only (no column alters).

create table if not exists gamehours.manual_logging (
  profile_id uuid primary key references gamehours.profiles(id) on delete cascade,
  enabled boolean not null default false,
  updated_at timestamptz not null default now()
);

create table if not exists gamehours.manual_session_meta (
  session_id uuid primary key references gamehours.sessions(id) on delete cascade,
  profile_id uuid not null references gamehours.profiles(id) on delete cascade,
  local_id text not null,
  revision integer not null default 1,
  updated_at timestamptz not null default now(),
  unique (profile_id, local_id)
);

create index if not exists manual_session_meta_profile_idx
  on gamehours.manual_session_meta (profile_id);

grant select, insert, update, delete on gamehours.manual_logging to service_role;
grant select, insert, update, delete on gamehours.manual_session_meta to service_role;
revoke all on gamehours.manual_logging from anon, authenticated;
revoke all on gamehours.manual_session_meta from anon, authenticated;
