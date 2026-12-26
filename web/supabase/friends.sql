-- Friends and live presence for Game Hours.
-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Safe to run again.
--
-- friendships holds one row per pair, in either direction. A pending row is a
-- request from requester_id to addressee_id; an accepted row is a friendship.
-- Presence has one row per profile and is written only while a tracked game is
-- active on the desktop app. Both tables stay private: the website reads and
-- writes them through /api/friends with the service key, and anon has no
-- table access. Realtime only carries a data-free "changed" broadcast.

create table if not exists gamehours.friendships (
  id uuid primary key default gen_random_uuid(),
  requester_id uuid not null references gamehours.profiles(id) on delete cascade,
  addressee_id uuid not null references gamehours.profiles(id) on delete cascade,
  status text not null default 'pending' check (status in ('pending', 'accepted')),
  created_at timestamptz not null default now(),
  responded_at timestamptz,
  constraint friendships_not_self check (requester_id <> addressee_id)
);

create unique index if not exists friendships_pair_key
  on gamehours.friendships (least(requester_id, addressee_id), greatest(requester_id, addressee_id));
create index if not exists friendships_requester_idx
  on gamehours.friendships (requester_id);
create index if not exists friendships_addressee_idx
  on gamehours.friendships (addressee_id);

create table if not exists gamehours.presence (
  profile_id uuid primary key references gamehours.profiles(id) on delete cascade,
  game text not null check (char_length(btrim(game)) between 1 and 120 and game = btrim(game)),
  started_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

alter table gamehours.friendships enable row level security;
alter table gamehours.presence enable row level security;

revoke all on gamehours.friendships from public, anon, authenticated;
revoke all on gamehours.presence from public, anon, authenticated;
grant usage on schema gamehours to service_role;
grant select, insert, update, delete on gamehours.friendships to service_role;
grant select, insert, update, delete on gamehours.presence to service_role;
