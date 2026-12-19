-- Daily playtime goal from the desktop Settings screen. 0 means off.
alter table if exists gamehours.profiles
  add column if not exists daily_goal_minutes integer not null default 0
  check (daily_goal_minutes between 0 and 1440);
