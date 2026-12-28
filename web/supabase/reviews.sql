-- Run once in the Supabase SQL editor for the Game Hours project.
-- Shared game notes and reviews for the public profile. Reviews are written
-- from the signed-in web dashboard with the account key; the public profile
-- only reads rows for opted-in public profiles and hides them when library
-- visibility is off. Safe to run again. Uses CREATE TABLE IF NOT EXISTS only.
-- Until this runs, the review endpoint degrades honestly and the public
-- profile simply shows no shared reviews.

create table if not exists gamehours.shared_reviews (
  profile_id uuid not null references gamehours.profiles(id) on delete cascade,
  game_key text not null,
  game_name text not null default '',
  half_stars smallint not null default 0 check (half_stars >= 0 and half_stars <= 10),
  verdict text not null default '',
  notes text not null default '',
  spoiler boolean not null default false,
  updated_at timestamptz not null default now(),
  primary key (profile_id, game_key)
);

create index if not exists shared_reviews_profile_idx on gamehours.shared_reviews (profile_id);
grant select, insert, update, delete on gamehours.shared_reviews to service_role;
revoke all on gamehours.shared_reviews from anon, authenticated;
