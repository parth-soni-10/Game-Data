-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- Adds the account "this is not a game" rules and the app identity columns on
-- gamehours.games (executable name + path pattern). Safe to run again.

create table if not exists gamehours.ignored_apps (
  profile_id uuid not null references gamehours.profiles(id) on delete cascade,
  exe text not null default '',
  path_pattern text not null default '',
  name text not null default '',
  deleted boolean not null default false,
  updated bigint not null default 0,
  primary key (profile_id, exe, path_pattern)
);

alter table gamehours.ignored_apps enable row level security;

grant usage on schema gamehours to service_role;
grant select, insert, update, delete on gamehours.ignored_apps to service_role;

alter table gamehours.games add column if not exists exe text;
alter table gamehours.games add column if not exists path_pattern text;

-- The laptop upload upserts game metadata and deletes an app row from
-- "Delete from library". The web Function does the same.
grant select, insert, update, delete on gamehours.games to service_role;
