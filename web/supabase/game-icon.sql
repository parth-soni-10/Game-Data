-- Run once in the Supabase SQL editor for project bdbmqbmhvqqjddweyvwh.
-- One tiny icon per game row: a 64 px PNG data URL from the Windows exe icon,
-- or a Steam capsule URL. The dashboard falls back to initials when null.
-- Uploads already work before this runs: they skip the icon column if it is
-- missing, and the dashboard can derive a Steam capsule from an existing cover.

alter table gamehours.games add column if not exists icon_url text;
