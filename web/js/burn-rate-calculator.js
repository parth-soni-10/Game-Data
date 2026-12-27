// Free burn rate calculator. Everything runs in the browser and uses the same
// net pace formula as src/extras.rs backlog_burn_rate.

(() => {
  'use strict';

  function parseHours(value) {
    const text = String(value === undefined || value === null ? '' : value).trim();
    if (!text) return null;
    const n = Number(text);
    if (!Number.isFinite(n) || n < 0) return null;
    return n;
  }

  function addDays(isoDate, days) {
    const date = new Date(isoDate + 'T00:00:00Z');
    if (Number.isNaN(date.getTime())) return '';
    date.setUTCDate(date.getUTCDate() + days);
    return date.toISOString().slice(0, 10);
  }

  function formatNumber(value) {
    const rounded = Math.round(value * 10) / 10;
    return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
  }

  function calculateBurnRate(input) {
    const remaining = parseHours(input && input.remaining);
    const beaten = parseHours(input && input.beaten);
    const added = parseHours(input && input.added);
    const today = typeof (input && input.today) === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(input.today) ? input.today : '';
    if (remaining === null || beaten === null || added === null || !today) {
      return { state: 'invalid', line: 'Enter non-negative hours for backlog, beaten and added.', note: '' };
    }
    const net = beaten - added;
    if (remaining <= 0) {
      return { state: 'empty', netHours: net, clearOn: '', line: 'There are 0 backlog hours left to clear.', note: 'Nothing left in the pile at this input.' };
    }
    if (net <= 0) {
      return {
        state: 'growing',
        netHours: net,
        clearOn: '',
        line: 'No clear date: ' + formatNumber(beaten) + ' h beaten a month against ' + formatNumber(added) + ' h added does not shrink the pile.',
        note: 'Net pace is ' + formatNumber(net) + ' h a month. Add more hours beaten or fewer hours added to see a date.',
      };
    }
    const days = Math.max(1, Math.ceil((remaining / net) * 30.44));
    const clearOn = addDays(today, days);
    return {
      state: 'clear',
      netHours: net,
      days,
      clearOn,
      line: 'At ' + formatNumber(beaten) + ' h beaten and ' + formatNumber(added) + ' h added a month, the remaining ' + formatNumber(remaining) + ' h clears around ' + clearOn + '.',
      note: 'That is about ' + formatNumber(days / 30.44) + ' months at a net ' + formatNumber(net) + ' h a month.',
    };
  }

  function todayIso() {
    const now = new Date();
    const local = new Date(now.getTime() - now.getTimezoneOffset() * 60000);
    return local.toISOString().slice(0, 10);
  }

  function render(result) {
    const box = document.getElementById('burn-result');
    const status = document.getElementById('burn-status');
    if (status) status.textContent = result.state === 'invalid' ? result.line : '';
    if (!box) return;
    if (result.state === 'invalid') {
      box.hidden = true;
      box.textContent = '';
      box.removeAttribute('data-state');
      return;
    }
    box.hidden = false;
    box.dataset.state = result.state;
    box.textContent = '';
    const line = document.createElement('p');
    line.textContent = result.line;
    box.appendChild(line);
    if (result.note) {
      const note = document.createElement('p');
      note.textContent = result.note;
      box.appendChild(note);
    }
  }

  function submit(event) {
    if (event && typeof event.preventDefault === 'function') event.preventDefault();
    const remaining = document.getElementById('burn-remaining');
    const beaten = document.getElementById('burn-beaten');
    const added = document.getElementById('burn-added');
    const result = calculateBurnRate({
      remaining: remaining ? remaining.value : '',
      beaten: beaten ? beaten.value : '',
      added: added ? added.value : '',
      today: todayIso(),
    });
    render(result);
  }

  if (typeof window !== 'undefined') {
    window.GHBurnRate = { calculateBurnRate, addDays, formatNumber };
  }
  if (typeof document === 'undefined') return;
  const form = document.getElementById('burn-form');
  if (form) form.addEventListener('submit', submit);
})();
