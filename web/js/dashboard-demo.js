// Demo mode for the public try-the-dashboard page. Loaded by dashboard-guard.js
// only when /dashboard?demo=1 is opened, before the real dashboard scripts.
// It feeds the real dashboard fixed sample data and answers the dashboard API
// calls locally, so no key is needed and no real account or server data is used.
(() => {
  'use strict';

  const SAMPLE_SUMMARY = {
  "app": "Game Hours",
  "profile": {
    "name": "Demo Player",
    "dailyGoalMinutes": 45
  },
  "dailyGoalMinutes": 45,
  "today": "2026-12-28",
  "weekStart": "2026-12-28",
  "totalSeconds": 61500,
  "weekSeconds": 9000,
  "totalActiveSeconds": 47970,
  "weekActiveSeconds": 7020,
  "activeSessionCount": 16,
  "days": [
    {
      "date": "2026-12-22",
      "seconds": 5400
    },
    {
      "date": "2026-12-23",
      "seconds": 4500
    },
    {
      "date": "2026-12-24",
      "seconds": 3600
    },
    {
      "date": "2026-12-25",
      "seconds": 0
    },
    {
      "date": "2026-12-26",
      "seconds": 3000
    },
    {
      "date": "2026-12-27",
      "seconds": 2700
    },
    {
      "date": "2026-12-28",
      "seconds": 9000
    }
  ],
  "games": [
    {
      "id": "g1",
      "name": "Hades II",
      "source": "Steam",
      "posterUrl": "",
      "artworkUrl": "",
      "iconUrl": "",
      "igdbId": null,
      "storeUrl": "",
      "steamAppId": null,
      "status": "completed",
      "startedOn": "2026-12-01",
      "finishedOn": "2026-12-20",
      "halfStars": 9,
      "verdict": "Great bosses",
      "notes": "Finish the epilogue",
      "seconds": 25200,
      "days": [
        0,
        0,
        0,
        0,
        0,
        0,
        3600
      ]
    },
    {
      "id": "g2",
      "name": "Celeste",
      "source": "Steam",
      "posterUrl": "",
      "artworkUrl": "",
      "iconUrl": "",
      "igdbId": null,
      "storeUrl": "",
      "steamAppId": null,
      "status": "finished",
      "startedOn": "2026-11-20",
      "finishedOn": "2026-11-30",
      "halfStars": 10,
      "verdict": "Perfect",
      "notes": "Every room is fair",
      "seconds": 16500,
      "days": [
        0,
        4500,
        0,
        0,
        3000,
        2700,
        2700
      ]
    },
    {
      "id": "g3",
      "name": "Hollow Knight",
      "source": "Steam",
      "posterUrl": "",
      "artworkUrl": "",
      "iconUrl": "",
      "igdbId": null,
      "storeUrl": "",
      "steamAppId": null,
      "status": "playing",
      "startedOn": "2026-12-22",
      "finishedOn": "",
      "halfStars": 8,
      "verdict": "Atmospheric",
      "notes": "",
      "seconds": 11700,
      "days": [
        5400,
        0,
        3600,
        0,
        0,
        0,
        2700
      ]
    },
    {
      "id": "g4",
      "name": "Balatro",
      "source": "Steam",
      "posterUrl": "",
      "artworkUrl": "",
      "iconUrl": "",
      "igdbId": null,
      "storeUrl": "",
      "steamAppId": null,
      "status": "on_hold",
      "startedOn": "2026-12-10",
      "finishedOn": "",
      "halfStars": 0,
      "verdict": "",
      "notes": "",
      "seconds": 8100,
      "days": [
        0,
        0,
        0,
        0,
        0,
        0,
        0
      ]
    }
  ],
  "weekSessions": [
    {
      "game": "Hades II",
      "source": "Steam",
      "startedAt": "2026-12-28T08:00:00.000Z",
      "endedAt": "2026-12-28T09:00:00.000Z",
      "seconds": 3600,
      "activeSeconds": 2808
    },
    {
      "game": "Celeste",
      "source": "Steam",
      "startedAt": "2026-12-28T09:00:00.000Z",
      "endedAt": "2026-12-28T09:45:00.000Z",
      "seconds": 2700,
      "activeSeconds": 2106
    },
    {
      "game": "Hollow Knight",
      "source": "Steam",
      "startedAt": "2026-12-28T10:00:00.000Z",
      "endedAt": "2026-12-28T10:45:00.000Z",
      "seconds": 2700,
      "activeSeconds": 2106
    }
  ],
  "recap": {
    "anchor": "2026-12-28",
    "week": {
      "kind": "week",
      "label": "Dec 28, 2026 – Jan 3, 2027",
      "startDate": "2026-12-28",
      "endDate": "2027-01-03",
      "previousLabel": "last week",
      "totalSeconds": 9000,
      "gamesPlayed": 3,
      "sessionCount": 3,
      "longestStreak": 1,
      "streakStart": "2026-12-28",
      "streakEnd": "2026-12-28",
      "finished": 1,
      "averageRating": 5,
      "ratedCount": 1,
      "changePercent": -57,
      "previousSeconds": 21000,
      "buckets": [
        {
          "date": "2026-12-28",
          "label": "Dec 28",
          "seconds": 9000
        },
        {
          "date": "2026-12-29",
          "label": "Dec 29",
          "seconds": 0
        },
        {
          "date": "2026-12-30",
          "label": "Dec 30",
          "seconds": 0
        },
        {
          "date": "2026-12-31",
          "label": "Dec 31",
          "seconds": 0
        },
        {
          "date": "2027-01-01",
          "label": "Jan 1",
          "seconds": 0
        },
        {
          "date": "2027-01-02",
          "label": "Jan 2",
          "seconds": 0
        },
        {
          "date": "2027-01-03",
          "label": "Jan 3",
          "seconds": 0
        }
      ],
      "busiest": {
        "index": 0,
        "label": "Dec 28",
        "date": "2026-12-28",
        "seconds": 9000
      },
      "games": [
        {
          "name": "Hades II",
          "source": "Steam",
          "seconds": 3600,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "completed",
          "startedOn": "2026-12-01",
          "finishedOn": "2026-12-20",
          "halfStars": 9,
          "verdict": "Great bosses",
          "notes": "Finish the epilogue"
        },
        {
          "name": "Celeste",
          "source": "Steam",
          "seconds": 2700,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "finished",
          "startedOn": "2026-11-20",
          "finishedOn": "2026-11-30",
          "halfStars": 10,
          "verdict": "Perfect",
          "notes": "Every room is fair"
        },
        {
          "name": "Hollow Knight",
          "source": "Steam",
          "seconds": 2700,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "playing",
          "startedOn": "2026-12-22",
          "finishedOn": "",
          "halfStars": 8,
          "verdict": "Atmospheric",
          "notes": ""
        }
      ],
      "heroArtUrl": "",
      "heroPosterUrl": "",
      "hasSessions": true
    },
    "month": {
      "kind": "month",
      "label": "December 2026",
      "startDate": "2026-12-01",
      "endDate": "2026-12-31",
      "previousLabel": "November",
      "totalSeconds": 61500,
      "gamesPlayed": 4,
      "sessionCount": 16,
      "longestStreak": 5,
      "streakStart": "2026-12-20",
      "streakEnd": "2026-12-24",
      "finished": 1,
      "averageRating": 5,
      "ratedCount": 5,
      "changePercent": null,
      "previousSeconds": 0,
      "buckets": [
        {
          "date": "2026-12-01",
          "label": "Dec 1",
          "seconds": 0
        },
        {
          "date": "2026-12-02",
          "label": "Dec 2",
          "seconds": 0
        },
        {
          "date": "2026-12-03",
          "label": "Dec 3",
          "seconds": 0
        },
        {
          "date": "2026-12-04",
          "label": "Dec 4",
          "seconds": 0
        },
        {
          "date": "2026-12-05",
          "label": "Dec 5",
          "seconds": 0
        },
        {
          "date": "2026-12-06",
          "label": "Dec 6",
          "seconds": 0
        },
        {
          "date": "2026-12-07",
          "label": "Dec 7",
          "seconds": 0
        },
        {
          "date": "2026-12-08",
          "label": "Dec 8",
          "seconds": 0
        },
        {
          "date": "2026-12-09",
          "label": "Dec 9",
          "seconds": 0
        },
        {
          "date": "2026-12-10",
          "label": "Dec 10",
          "seconds": 3600
        },
        {
          "date": "2026-12-11",
          "label": "Dec 11",
          "seconds": 0
        },
        {
          "date": "2026-12-12",
          "label": "Dec 12",
          "seconds": 2700
        },
        {
          "date": "2026-12-13",
          "label": "Dec 13",
          "seconds": 0
        },
        {
          "date": "2026-12-14",
          "label": "Dec 14",
          "seconds": 5400
        },
        {
          "date": "2026-12-15",
          "label": "Dec 15",
          "seconds": 3600
        },
        {
          "date": "2026-12-16",
          "label": "Dec 16",
          "seconds": 3600
        },
        {
          "date": "2026-12-17",
          "label": "Dec 17",
          "seconds": 0
        },
        {
          "date": "2026-12-18",
          "label": "Dec 18",
          "seconds": 7200
        },
        {
          "date": "2026-12-19",
          "label": "Dec 19",
          "seconds": 0
        },
        {
          "date": "2026-12-20",
          "label": "Dec 20",
          "seconds": 5400
        },
        {
          "date": "2026-12-21",
          "label": "Dec 21",
          "seconds": 1800
        },
        {
          "date": "2026-12-22",
          "label": "Dec 22",
          "seconds": 5400
        },
        {
          "date": "2026-12-23",
          "label": "Dec 23",
          "seconds": 4500
        },
        {
          "date": "2026-12-24",
          "label": "Dec 24",
          "seconds": 3600
        },
        {
          "date": "2026-12-25",
          "label": "Dec 25",
          "seconds": 0
        },
        {
          "date": "2026-12-26",
          "label": "Dec 26",
          "seconds": 3000
        },
        {
          "date": "2026-12-27",
          "label": "Dec 27",
          "seconds": 2700
        },
        {
          "date": "2026-12-28",
          "label": "Dec 28",
          "seconds": 9000
        },
        {
          "date": "2026-12-29",
          "label": "Dec 29",
          "seconds": 0
        },
        {
          "date": "2026-12-30",
          "label": "Dec 30",
          "seconds": 0
        },
        {
          "date": "2026-12-31",
          "label": "Dec 31",
          "seconds": 0
        }
      ],
      "busiest": {
        "index": 27,
        "label": "Dec 28",
        "date": "2026-12-28",
        "seconds": 9000
      },
      "games": [
        {
          "name": "Hades II",
          "source": "Steam",
          "seconds": 25200,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "completed",
          "startedOn": "2026-12-01",
          "finishedOn": "2026-12-20",
          "halfStars": 9,
          "verdict": "Great bosses",
          "notes": "Finish the epilogue"
        },
        {
          "name": "Celeste",
          "source": "Steam",
          "seconds": 16500,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "finished",
          "startedOn": "2026-11-20",
          "finishedOn": "2026-11-30",
          "halfStars": 10,
          "verdict": "Perfect",
          "notes": "Every room is fair"
        },
        {
          "name": "Hollow Knight",
          "source": "Steam",
          "seconds": 11700,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "playing",
          "startedOn": "2026-12-22",
          "finishedOn": "",
          "halfStars": 8,
          "verdict": "Atmospheric",
          "notes": ""
        },
        {
          "name": "Balatro",
          "source": "Steam",
          "seconds": 8100,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "on_hold",
          "startedOn": "2026-12-10",
          "finishedOn": "",
          "halfStars": 0,
          "verdict": "",
          "notes": ""
        }
      ],
      "heroArtUrl": "",
      "heroPosterUrl": "",
      "hasSessions": true
    },
    "year": {
      "kind": "year",
      "label": "2026",
      "startDate": "2026-01-01",
      "endDate": "2026-12-31",
      "previousLabel": "2025",
      "totalSeconds": 61500,
      "gamesPlayed": 4,
      "sessionCount": 16,
      "longestStreak": 5,
      "streakStart": "2026-12-20",
      "streakEnd": "2026-12-24",
      "finished": 1,
      "averageRating": 5,
      "ratedCount": 5,
      "changePercent": null,
      "previousSeconds": 0,
      "buckets": [
        {
          "date": "2026-01-01",
          "label": "Jan",
          "seconds": 0
        },
        {
          "date": "2026-02-01",
          "label": "Feb",
          "seconds": 0
        },
        {
          "date": "2026-03-01",
          "label": "Mar",
          "seconds": 0
        },
        {
          "date": "2026-04-01",
          "label": "Apr",
          "seconds": 0
        },
        {
          "date": "2026-05-01",
          "label": "May",
          "seconds": 0
        },
        {
          "date": "2026-06-01",
          "label": "Jun",
          "seconds": 0
        },
        {
          "date": "2026-07-01",
          "label": "Jul",
          "seconds": 0
        },
        {
          "date": "2026-08-01",
          "label": "Aug",
          "seconds": 0
        },
        {
          "date": "2026-09-01",
          "label": "Sep",
          "seconds": 0
        },
        {
          "date": "2026-10-01",
          "label": "Oct",
          "seconds": 0
        },
        {
          "date": "2026-11-01",
          "label": "Nov",
          "seconds": 0
        },
        {
          "date": "2026-12-01",
          "label": "Dec",
          "seconds": 61500
        }
      ],
      "busiest": {
        "index": 11,
        "label": "Dec",
        "date": "2026-12-01",
        "seconds": 61500
      },
      "games": [
        {
          "name": "Hades II",
          "source": "Steam",
          "seconds": 25200,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "completed",
          "startedOn": "2026-12-01",
          "finishedOn": "2026-12-20",
          "halfStars": 9,
          "verdict": "Great bosses",
          "notes": "Finish the epilogue"
        },
        {
          "name": "Celeste",
          "source": "Steam",
          "seconds": 16500,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "finished",
          "startedOn": "2026-11-20",
          "finishedOn": "2026-11-30",
          "halfStars": 10,
          "verdict": "Perfect",
          "notes": "Every room is fair"
        },
        {
          "name": "Hollow Knight",
          "source": "Steam",
          "seconds": 11700,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "playing",
          "startedOn": "2026-12-22",
          "finishedOn": "",
          "halfStars": 8,
          "verdict": "Atmospheric",
          "notes": ""
        },
        {
          "name": "Balatro",
          "source": "Steam",
          "seconds": 8100,
          "posterUrl": "",
          "artworkUrl": "",
          "iconUrl": "",
          "igdbId": null,
          "storeUrl": "",
          "steamAppId": null,
          "status": "on_hold",
          "startedOn": "2026-12-10",
          "finishedOn": "",
          "halfStars": 0,
          "verdict": "",
          "notes": ""
        }
      ],
      "heroArtUrl": "",
      "heroPosterUrl": "",
      "hasSessions": true
    }
  },
  "heatmap": [
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      3600,
      2700,
      2700,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      5400,
      1800,
      0,
      0,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      3600,
      3600,
      1800,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      3600,
      4500,
      0,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      7200,
      0,
      0,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      3600,
      3600,
      0,
      0,
      0,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      3000,
      0,
      0,
      0,
      2700,
      0,
      0
    ],
    [
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      0,
      2700,
      0,
      0,
      3600,
      1800,
      0,
      0,
      0
    ]
  ],
  "shelves": [
    {
      "id": "s1",
      "name": "Comfort games",
      "games": [
        "Hades II",
        "Celeste"
      ]
    },
    {
      "id": "s2",
      "name": "Play next",
      "games": [
        "Hollow Knight"
      ]
    }
  ],
  "tiers": {
    "rows": [
      {
        "id": "s",
        "label": "S",
        "games": [
          "Celeste"
        ]
      },
      {
        "id": "a",
        "label": "A",
        "games": [
          "Hades II"
        ]
      },
      {
        "id": "b",
        "label": "B",
        "games": []
      },
      {
        "id": "c",
        "label": "C",
        "games": [
          "Hollow Knight"
        ]
      },
      {
        "id": "d",
        "label": "D",
        "games": [
          "Balatro"
        ]
      }
    ],
    "unranked": []
  },
  "lastUpdated": "2026-12-28T09:15:00.000Z",
  "truncated": false,
  "devices": [
    {
      "name": "Demo-PC",
      "kind": "pc",
      "lastSeen": "2026-12-28T09:15:00Z"
    },
    {
      "name": "Game Hours Web",
      "kind": "web",
      "lastSeen": "2026-12-27T18:40:00Z"
    }
  ]
};

  const nativeFetch = typeof window.fetch === 'function' ? window.fetch.bind(window) : null;
  const demoKey = 'demo-sample-data';

  let account = {
    username: 'Demo_Player',
    displayName: 'Demo_Player',
    leaderboardOptIn: true,
    usernameLocked: false,
    usernameLockedUntil: null,
  };
  let privacy = { hours: true, library: true, wrapped: true, achievements: true };
  const reviews = [
    {
      game: 'Hades II',
      gameKey: 'hades ii',
      halfStars: 9,
      verdict: 'Great bosses',
      notes: 'Sample spoiler note: the epilogue is worth finishing.',
      spoiler: true,
      updatedAt: '2026-12-27T10:00:00.000Z',
    },
  ];
  const leaderboard = {
    ok: true,
    range: 'all',
    rangeLabel: 'All time',
    games: [
      { rank: 1, name: 'Hades II', seconds: 25200 },
      { rank: 2, name: 'Celeste', seconds: 16500 },
      { rank: 3, name: 'Hollow Knight', seconds: 11700 },
      { rank: 4, name: 'Balatro', seconds: 8100 },
    ],
    players: [
      { rank: 1, username: 'Sample_Player_2', seconds: 72000 },
      { rank: 2, username: 'Demo_Player', seconds: 61500 },
      { rank: 3, username: 'Sample_Player_3', seconds: 28800 },
    ],
  };

  // Keep any real sign-in key untouched: only this demo document sees this
  // sample key, and forget removes are ignored for the key in demo mode.
  try {
    const proto = window.Storage && window.Storage.prototype;
    if (proto) {
      const realGet = proto.getItem;
      const realSet = proto.setItem;
      const realRemove = proto.removeItem;
      proto.getItem = function getItem(key) {
        if (key === 'gamehours.key') return demoKey;
        return realGet.call(this, key);
      };
      proto.setItem = function setItem(key, value) {
        if (key === 'gamehours.key') return;
        return realSet.call(this, key, value);
      };
      proto.removeItem = function removeItem(key) {
        if (key === 'gamehours.key') return;
        return realRemove.call(this, key);
      };
    }
  } catch (_) {
    // Storage can be blocked; the demo still runs on the local sample data.
  }

  window.__GAMEHOURS_DEMO__ = true;

  function json(data, status) {
    return new Response(JSON.stringify(data), {
      status: status || 200,
      headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' },
    });
  }

  function bodyOf(init) {
    try {
      return init && typeof init.body === 'string' ? JSON.parse(init.body) : {};
    } catch (_) {
      return {};
    }
  }

  function cleanReview(input) {
    const game = String(input && input.game || 'Game').trim().slice(0, 200) || 'Game';
    const stars = Math.max(0, Math.min(10, Math.round(Number(input && input.halfStars) || 0)));
    return {
      game,
      gameKey: game.toLowerCase(),
      halfStars: stars,
      verdict: String(input && input.verdict || '').trim().slice(0, 120),
      notes: String(input && input.notes || '').trim().slice(0, 2000),
      spoiler: Boolean(input && input.spoiler === true),
      updatedAt: new Date().toISOString(),
    };
  }

  function handleApi(path, init, search) {
    const body = bodyOf(init);
    if (path === '/api/summary') return json(SAMPLE_SUMMARY);
    if (path === '/api/leaderboard') return json(leaderboard);
    if (path === '/api/profile') {
      const match = String(search || '').match(/[?&]name=([^&]*)/);
      let name = '';
      try { name = decodeURIComponent(match ? match[1] : '').trim(); } catch (_) { name = ''; }
      const player = leaderboard.players.find((row) => row.username.toLowerCase() === name.toLowerCase());
      if (!player) return json({ ok: false, error: 'not_found' }, 404);
      return json({
        ok: true,
        public: true,
        profile: {
          displayName: player.username,
          totalSeconds: player.seconds,
          sessionCount: 6,
          topGames: leaderboard.games.map((game) => ({ name: game.name, seconds: game.seconds })),
          recentActivity: [{ game: 'Hades II', startedAt: '2026-12-27T18:00:00.000Z', seconds: 3600 }],
          playDays: [{ date: '2026-12-27', seconds: 3600 }, { date: '2026-12-26', seconds: 5400 }],
        },
      });
    }
    if (path === '/api/app-rule') return json({ ok: true });
    if (path === '/api/posters') {
      return json({ ok: true, matched: '', posterUrl: '', artworkUrl: '', iconUrl: '', source: '' });
    }
    if (path === '/api/account') {
      const action = String(body.action || 'get').toLowerCase();
      if (action === 'check') return json({ ok: true, available: true });
      if (action === 'username') {
        const raw = String(body.username || '').trim();
        if (!/^[A-Za-z0-9_]{3,20}$/.test(raw)) return json({ error: 'invalid_username' }, 400);
        account = { ...account, username: raw, displayName: raw, usernameLocked: true, usernameLockedUntil: new Date(Date.now() + 15 * 86400000).toISOString() };
        return json({ ok: true, account: { ...account } });
      }
      if (action === 'leaderboard') {
        account = { ...account, leaderboardOptIn: body.leaderboardOptIn === true };
        return json({ ok: true, account: { ...account } });
      }
      if (action === 'export') {
        return json({ ok: true, export: { exportedAt: new Date().toISOString(), account: { ...account }, games: SAMPLE_SUMMARY.games, sessions: [] } });
      }
      if (action === 'delete') {
        account = { ...account, username: '', displayName: 'Player', leaderboardOptIn: false, usernameLocked: false, usernameLockedUntil: null };
        return json({ ok: true, account: { ...account } });
      }
      return json({ ok: true, account: { ...account } });
    }
    if (path === '/api/friends') {
      return json({
        ok: true,
        account: { public: true, username: account.username, displayName: account.displayName },
        friends: [],
        incoming: [],
        outgoing: [],
        you: { online: false },
      });
    }
    if (path === '/api/social') {
      if (String(body.action || '').toLowerCase() === 'privacy_set' && body.privacy && typeof body.privacy === 'object') {
        privacy = {
          hours: body.privacy.hours !== false,
          library: body.privacy.library !== false,
          wrapped: body.privacy.wrapped !== false,
          achievements: body.privacy.achievements !== false,
        };
      }
      return json({ ok: true, privacy: { ...privacy } });
    }
    if (path === '/api/manual-session') {
      const action = String(body.action || 'get').toLowerCase();
      if (action === 'get') return json({ ok: true, enabled: false, sessions: [] });
      if (action === 'set_enabled') return json({ ok: true, enabled: body.enabled === true, sessions: [] });
      return json({ ok: true, enabled: false, sessions: [] });
    }
    if (path === '/api/review') {
      const action = String(body.action || 'list').toLowerCase();
      if (action === 'save') {
        const clean = cleanReview(body.review);
        const index = reviews.findIndex((row) => row.gameKey === clean.gameKey);
        if (index >= 0) reviews[index] = clean;
        else reviews.push(clean);
        return json({ ok: true, review: { ...clean } });
      }
      if (action === 'delete') {
        const key = String(body.game || (body.review && body.review.game) || '').trim().toLowerCase();
        const index = reviews.findIndex((row) => row.gameKey === key);
        if (index >= 0) reviews.splice(index, 1);
        return json({ ok: true, deleted: index >= 0 ? 1 : 0 });
      }
      return json({ ok: true, available: true, reviews: reviews.map((row) => ({ ...row })) });
    }
    return json({ ok: true });
  }

  window.fetch = function demoFetch(input, init) {
    let raw = '';
    if (typeof input === 'string') raw = input;
    else if (input && typeof input.url === 'string') raw = input.url;
    let path = raw;
    let search = '';
    try {
      const parsed = new URL(raw, (window.location && window.location.href) || 'https://gamehours.pages.dev');
      path = parsed.pathname;
      search = parsed.search;
    } catch (_) {
      path = raw;
    }
    if (path.startsWith('/api/')) return Promise.resolve(handleApi(path, init, search));
    if (nativeFetch) return nativeFetch(input, init);
    return Promise.reject(new Error('Demo fetch is unavailable'));
  };
})();
