// Pure tests for the play-style archetype, challenges and TV slides.
import test from 'node:test';
import assert from 'node:assert/strict';
import { playStyleArchetype, buildChallenges, tvSlides, fmtHours, activeSplit } from '../web/js/insights-model.js';
import { nextSlide, gamepadAction } from '../web/js/tv-mode.js';

function summary(extra = {}) {
  return {
    totalSeconds: 36000,
    weekSeconds: 7200,
    days: [
      { date: '2026-12-21', seconds: 3600 },
      { date: '2026-12-22', seconds: 3600 },
      { date: '2026-12-23', seconds: 0 },
      { date: '2026-12-24', seconds: 0 },
      { date: '2026-12-25', seconds: 0 },
      { date: '2026-12-26', seconds: 0 },
      { date: '2026-12-27', seconds: 0 },
    ],
    games: [
      { name: 'Hades II', seconds: 28800 },
      { name: 'Celeste', seconds: 7200 },
    ],
    weekSessions: [
      { game: 'Hades II', startedAt: '2026-12-21T10:00:00Z', seconds: 3600 },
      { game: 'Celeste', startedAt: '2026-12-22T10:00:00Z', seconds: 3600 },
    ],
    recap: {
      week: { totalSeconds: 7200, gamesPlayed: 2, finished: 0 },
      month: { totalSeconds: 28800, gamesPlayed: 3, finished: 0 },
      year: { totalSeconds: 36000, gamesPlayed: 3, finished: 0 },
    },
    ...extra,
  };
}

test('no history gives no archetype and no challenges', () => {
  assert.equal(playStyleArchetype(null), null);
  assert.equal(playStyleArchetype({ totalSeconds: 0, games: [] }), null);
  assert.deepEqual(buildChallenges({ totalSeconds: 0 }), []);
  assert.deepEqual(tvSlides({ totalSeconds: 0 }), []);
});

test('focused archetype is justified by the real top-game share', () => {
  const result = playStyleArchetype(summary());
  assert.equal(result.label, 'Focused');
  assert.match(result.summary, /Hades II at 80%/);
  assert.ok(result.evidence.some((line) => line.includes('80% of play time on Hades II')));
  assert.ok(result.evidence.some((line) => line.includes('10h across 2 games')));
});

test('marathoner, finisher, sampler and regular each use real numbers', () => {
  const marathon = playStyleArchetype(summary({
    games: [{ name: 'A', seconds: 18000 }, { name: 'B', seconds: 18000 }],
    weekSessions: [{ game: 'A', startedAt: '2026-12-21T10:00:00Z', seconds: 4 * 3600 }],
  }));
  assert.equal(marathon.label, 'Marathoner');
  assert.match(marathon.summary, /Longest session this week: 4h/);
  assert.ok(marathon.evidence.some((line) => line.includes('Longest session this week: 4h')));

  const finisher = playStyleArchetype(summary({
    recap: {
      week: { totalSeconds: 7200, gamesPlayed: 2, finished: 0 },
      month: { totalSeconds: 28800, gamesPlayed: 3, finished: 4 },
      year: { totalSeconds: 36000 },
    },
  }));
  assert.equal(finisher.label, 'Finisher');
  assert.match(finisher.summary, /4 games marked finished/);

  const sampler = playStyleArchetype(summary({
    games: [
      { name: 'A', seconds: 4000 }, { name: 'B', seconds: 3900 }, { name: 'C', seconds: 3800 },
      { name: 'D', seconds: 3700 }, { name: 'E', seconds: 3600 },
    ],
    totalSeconds: 19000,
    recap: {
      week: { totalSeconds: 7200, gamesPlayed: 3, finished: 0 },
      month: { totalSeconds: 19000, gamesPlayed: 5, finished: 0 },
    },
  }));
  assert.equal(sampler.label, 'Sampler');
  assert.match(sampler.summary, /5 different games this month/);

  const regular = playStyleArchetype(summary({
    days: [
      { date: '2026-12-21', seconds: 100 }, { date: '2026-12-22', seconds: 100 },
      { date: '2026-12-23', seconds: 100 }, { date: '2026-12-24', seconds: 100 },
      { date: '2026-12-25', seconds: 0 }, { date: '2026-12-26', seconds: 0 },
      { date: '2026-12-27', seconds: 0 },
    ],
    games: [{ name: 'A', seconds: 4000 }, { name: 'B', seconds: 3600 }],
    totalSeconds: 7600,
    recap: {
      week: { totalSeconds: 300, gamesPlayed: 2, finished: 0 },
      month: { totalSeconds: 7600, gamesPlayed: 2, finished: 0 },
    },
  }));
  assert.equal(regular.label, 'Regular');
  assert.match(regular.summary, /4 of the last 7 days/);
});

test('challenges track real weekly and monthly progress with done state', () => {
  const list = buildChallenges(summary({
    recap: {
      week: { totalSeconds: 10 * 3600, gamesPlayed: 2, finished: 1 },
      month: { totalSeconds: 5 * 3600, gamesPlayed: 2, finished: 0 },
    },
    weekSessions: [
      { game: 'A', seconds: 3600 }, { game: 'B', seconds: 3600 }, { game: 'A', seconds: 3600 },
      { game: 'B', seconds: 3600 }, { game: 'A', seconds: 3600 },
    ],
  }));
  const byId = Object.fromEntries(list.map((item) => [item.id, item]));
  assert.equal(byId['week-hours'].done, true);
  assert.equal(byId['week-hours'].pct, 100);
  assert.equal(byId['week-sessions'].done, true);
  assert.equal(byId['week-sessions'].progress, 5);
  assert.equal(byId['week-finish'].done, true);
  assert.equal(byId['month-hours'].done, false);
  assert.equal(byId['month-hours'].progress, 5 * 3600);
  assert.equal(byId['month-hours'].pct, 20);
  assert.equal(byId['month-games'].progress, 2);
  assert.equal(byId['month-finish'].pct, 0);
  assert.equal(list.length, 6);
});

test('active input split shows both numbers and stays honest without active data', () => {
  assert.equal(activeSplit(null), null);
  const none = activeSplit(summary());
  assert.equal(none.hasData, false);
  assert.equal(none.activeSeconds, 0);
  assert.equal(none.recordedSeconds, 36000);
  const real = activeSplit(summary({ totalActiveSeconds: 27000, weekActiveSeconds: 5400, activeSessionCount: 8 }));
  assert.equal(real.hasData, true);
  assert.equal(real.activeSeconds, 27000);
  assert.equal(real.recordedSeconds, 36000);
  assert.equal(real.pct, 75);
  assert.equal(real.weekActiveSeconds, 5400);
  assert.equal(real.sessions, 8);
  const capped = activeSplit(summary({ totalActiveSeconds: 999999, weekActiveSeconds: 999999, activeSessionCount: 1 }));
  assert.equal(capped.activeSeconds, 36000);
  assert.equal(capped.weekActiveSeconds, 7200);
  assert.equal(capped.pct, 100);
});

test('TV slides carry only real recap numbers', () => {
  const slides = tvSlides(summary({
    recap: {
      week: { totalSeconds: 7200, gamesPlayed: 2, finished: 1 },
      month: { totalSeconds: 28800, gamesPlayed: 3, finished: 0 },
      year: { totalSeconds: 36000 },
    },
  }));
  assert.ok(slides.length >= 5);
  assert.equal(slides[0].kicker, 'All-time play time');
  assert.equal(slides[0].title, '10h');
  assert.equal(slides[1].title, '2h');
  assert.equal(slides[2].title, 'Hades II');
  assert.equal(slides[3].kicker, 'Play style');
  assert.equal(slides[3].title, 'Focused');
  assert.equal(slides[4].kicker, 'Challenges');
  assert.match(slides[4].title, /of 6 complete/);
  assert.ok(slides.every((slide) => slide.kicker && slide.title && slide.body));
});

test('fmtHours formats real durations and TV navigation wraps', () => {
  assert.equal(fmtHours(3600), '1h');
  assert.equal(fmtHours(5400), '1h 30m');
  assert.equal(fmtHours(120), '2m');
  assert.equal(nextSlide(0, 1, 3), 1);
  assert.equal(nextSlide(2, 1, 3), 0);
  assert.equal(nextSlide(0, -1, 3), 2);
  assert.equal(nextSlide(0, 1, 0), 0);
});

test('gamepad D-pad, A/B and Start map to TV actions once per press', () => {
  const buttons = (pressed) => Array.from({ length: 16 }, (_, i) => ({ pressed: pressed.includes(i) }));
  assert.equal(gamepadAction({ buttons: buttons([13]), axes: [0, 0] }), 'next');
  assert.equal(gamepadAction({ buttons: buttons([13]), axes: [0, 0] }, { 13: true }), null);
  assert.equal(gamepadAction({ buttons: buttons([12]), axes: [0, 0] }), 'prev');
  assert.equal(gamepadAction({ buttons: buttons([9]), axes: [0, 0] }), 'toggle');
  assert.equal(gamepadAction({ buttons: buttons([0]), axes: [0, 0] }), 'next');
  assert.equal(gamepadAction({ buttons: buttons([1]), axes: [0, 0] }), 'prev');
  assert.equal(gamepadAction({ buttons: buttons([]), axes: [-0.9, 0] }), 'prev');
  assert.equal(gamepadAction({ buttons: buttons([]), axes: [-0.9, 0] }, { axisX: -0.9 }), null);
  assert.equal(gamepadAction(null), null);
});
