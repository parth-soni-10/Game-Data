// Pure play-habit helpers for the dashboard insights and TV mode.
// Every label and number comes from the signed-in recap data; nothing is faked.

const HOUR = 3600;

function num(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

export function fmtHours(seconds) {
  const total = Math.round(num(seconds));
  const hours = Math.floor(total / 3600);
  const minutes = Math.round((total % 3600) / 60);
  if (hours <= 0) return `${minutes}m`;
  if (minutes <= 0) return `${hours}h`;
  return `${hours}h ${minutes}m`;
}

function gameList(summary) {
  const raw = summary && Array.isArray(summary.games) ? summary.games : [];
  return raw
    .filter((game) => game && typeof game.name === 'string' && game.name.trim() && num(game.seconds) > 0)
    .map((game) => ({ name: game.name.trim(), seconds: num(game.seconds) }))
    .sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));
}

// A short real play-style summary from the player's own history, with the
// numbers that justify the label. Returns null when there is no history yet.
export function playStyleArchetype(summary) {
  const total = num(summary && summary.totalSeconds);
  if (!summary || total <= 0) return null;
  const games = gameList(summary);
  if (games.length === 0) return null;
  const top = games[0];
  const topShare = top.seconds / total;
  const week = (summary.recap && summary.recap.week) || {};
  const month = (summary.recap && summary.recap.month) || {};
  const sessions = Array.isArray(summary.weekSessions) ? summary.weekSessions : [];
  const weekSeconds = num(week.totalSeconds) || num(summary.weekSeconds);
  const weekCount = sessions.length;
  const avgSession = weekCount > 0 ? weekSeconds / weekCount : 0;
  const longest = sessions.reduce((max, item) => Math.max(max, num(item && item.seconds)), 0);
  const finishedMonth = num(month.finished);
  const monthGames = num(month.gamesPlayed);
  const activeDays = Array.isArray(summary.days)
    ? summary.days.filter((day) => day && num(day.seconds) > 0).length
    : 0;
  const evidence = [
    `${fmtHours(total)} across ${games.length} ${games.length === 1 ? 'game' : 'games'}`,
    `${top.name} is ${Math.round(topShare * 100)}% of all play time`,
  ];
  if (finishedMonth >= 2) {
    return {
      label: 'Finisher',
      summary: `You finish what you start: ${finishedMonth} games marked finished this month.`,
      evidence: [`${finishedMonth} games finished this month`, ...evidence],
    };
  }
  if (longest >= 3 * HOUR || avgSession >= 1.5 * HOUR) {
    const detail = longest >= 3 * HOUR
      ? `Longest session this week: ${fmtHours(longest)}.`
      : `Average session this week: ${fmtHours(avgSession)}.`;
    return {
      label: 'Marathoner',
      summary: `You settle in for long sessions. ${detail}`,
      evidence: [detail.trim(), ...evidence],
    };
  }
  if (topShare >= 0.6) {
    return {
      label: 'Focused',
      summary: `One game holds most of your time: ${top.name} at ${Math.round(topShare * 100)}% of all play time.`,
      evidence: [`${Math.round(topShare * 100)}% of play time on ${top.name}`, evidence[0]],
    };
  }
  if (monthGames >= 5 && topShare < 0.5) {
    return {
      label: 'Sampler',
      summary: `You jump between games: ${monthGames} different games this month and no single game above half your time.`,
      evidence: [`${monthGames} different games this month`, ...evidence],
    };
  }
  if (activeDays >= 4) {
    return {
      label: 'Regular',
      summary: `A steady routine: you played on ${activeDays} of the last 7 days.`,
      evidence: [`Played on ${activeDays} of the last 7 days`, ...evidence],
    };
  }
  return {
    label: 'Explorer',
    summary: `You are building your history: ${fmtHours(total)} across ${games.length} ${games.length === 1 ? 'game' : 'games'}.`,
    evidence,
  };
}

// Weekly and monthly challenges computed from the real recap data. Progress
// is the raw real amount; pct is clamped to 0..100. No participants are faked.
export function buildChallenges(summary) {
  if (!summary || num(summary.totalSeconds) <= 0) return [];
  const week = (summary.recap && summary.recap.week) || {};
  const month = (summary.recap && summary.recap.month) || {};
  const sessions = Array.isArray(summary.weekSessions) ? summary.weekSessions.length : 0;
  const list = [
    {
      id: 'week-hours',
      period: 'This week',
      title: 'Play 10 hours this week',
      kind: 'seconds',
      target: 10 * HOUR,
      progress: num(week.totalSeconds) || num(summary.weekSeconds),
    },
    {
      id: 'week-sessions',
      period: 'This week',
      title: 'Play 5 sessions this week',
      kind: 'count',
      target: 5,
      progress: sessions,
    },
    {
      id: 'week-finish',
      period: 'This week',
      title: 'Finish 1 game this week',
      kind: 'count',
      target: 1,
      progress: num(week.finished),
    },
    {
      id: 'month-hours',
      period: 'This month',
      title: 'Play 25 hours this month',
      kind: 'seconds',
      target: 25 * HOUR,
      progress: num(month.totalSeconds),
    },
    {
      id: 'month-games',
      period: 'This month',
      title: 'Play 3 different games this month',
      kind: 'count',
      target: 3,
      progress: num(month.gamesPlayed),
    },
    {
      id: 'month-finish',
      period: 'This month',
      title: 'Finish 2 games this month',
      kind: 'count',
      target: 2,
      progress: num(month.finished),
    },
  ];
  return list.map((item) => {
    const pct = Math.min(100, Math.max(0, Math.round((item.progress / item.target) * 100)));
    return { ...item, pct, done: item.progress >= item.target };
  });
}

// Active input time next to recorded time. Returns null without history;
// hasData is false (with an honest note in the UI) until active time exists.
export function activeSplit(summary) {
  if (!summary) return null;
  const recorded = num(summary.totalSeconds);
  if (recorded <= 0) return null;
  const active = Math.min(recorded, num(summary.totalActiveSeconds));
  const weekRecorded = num(summary.weekSeconds) || num((summary.recap && summary.recap.week && summary.recap.week.totalSeconds) || 0);
  const weekActive = Math.min(weekRecorded, num(summary.weekActiveSeconds));
  const sessions = Math.max(0, Math.trunc(Number(summary.activeSessionCount) || 0));
  return {
    recordedSeconds: recorded,
    activeSeconds: active,
    weekRecordedSeconds: weekRecorded,
    weekActiveSeconds: weekActive,
    pct: Math.min(100, Math.round((active / recorded) * 100)),
    hasData: active > 0 && sessions > 0,
    sessions,
  };
}

// Slides for the full-screen TV view. Empty when there is no real data.
export function tvSlides(summary) {
  const total = num(summary && summary.totalSeconds);
  if (!summary || total <= 0) return [];
  const games = gameList(summary);
  const slides = [];
  slides.push({
    kicker: 'All-time play time',
    title: fmtHours(total),
    body: `${games.length} ${games.length === 1 ? 'game' : 'games'} played`,
  });
  const week = (summary.recap && summary.recap.week) || {};
  const weekSeconds = num(week.totalSeconds) || num(summary.weekSeconds);
  slides.push({
    kicker: 'This week',
    title: fmtHours(weekSeconds),
    body: `${num(week.gamesPlayed)} ${num(week.gamesPlayed) === 1 ? 'game' : 'games'} · ${num(week.finished)} finished`,
  });
  if (games.length > 0) {
    slides.push({
      kicker: 'Top game',
      title: games[0].name,
      body: `${fmtHours(games[0].seconds)} played all time`,
    });
  }
  const archetype = playStyleArchetype(summary);
  if (archetype) {
    slides.push({
      kicker: 'Play style',
      title: archetype.label,
      body: archetype.summary,
    });
  }
  const challenges = buildChallenges(summary);
  if (challenges.length > 0) {
    const done = challenges.filter((item) => item.done).length;
    const next = challenges.find((item) => !item.done) || challenges[0];
    slides.push({
      kicker: 'Challenges',
      title: `${done} of ${challenges.length} complete`,
      body: next.done
        ? 'Every weekly and monthly challenge is done.'
        : `Next: ${next.title} (${next.pct}%)`,
    });
  }
  if (games.length > 1) {
    slides.push({
      kicker: 'Top games',
      title: games.slice(0, 3).map((game) => game.name).join(' · '),
      body: games.slice(0, 3).map((game) => fmtHours(game.seconds)).join(' · '),
    });
  }
  return slides;
}
