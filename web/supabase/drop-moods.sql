-- Run once in the Supabase SQL editor for the Game Hours project after the
-- updated web upload API is live. It removes the retired mood tags column;
-- sessions, ratings and finished marks stay untouched.

alter table gamehours.sessions drop column if exists moods;
