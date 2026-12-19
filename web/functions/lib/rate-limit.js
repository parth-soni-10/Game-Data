// Small in-memory per-client rate limiter for read and account functions.
// Each Cloudflare isolate keeps its own buckets, like the upload and poster
// limiters.

export function clientAddress(request) {
  const headers = request && request.headers;
  if (!headers || typeof headers.get !== 'function') return 'unknown';
  const raw = headers.get('cf-connecting-ip') || headers.get('x-forwarded-for') || '';
  return String(raw).split(',')[0].trim().slice(0, 80) || 'unknown';
}

export function createRateLimiter(maxPerWindow, windowMs = 60 * 1000) {
  const buckets = new Map();
  return {
    take(address) {
      const key = address || 'unknown';
      const now = Date.now();
      const cutoff = now - windowMs;
      const hits = (buckets.get(key) || []).filter((time) => time > cutoff);
      if (hits.length >= maxPerWindow) {
        const retryAfter = Math.max(1, Math.ceil((hits[0] + windowMs - now) / 1000));
        buckets.set(key, hits);
        return { allowed: false, retryAfter };
      }
      hits.push(now);
      buckets.set(key, hits);
      if (buckets.size > 500) {
        for (const [bucket, times] of buckets) {
          if (!times.some((time) => time > cutoff)) buckets.delete(bucket);
        }
      }
      return { allowed: true, retryAfter: 0 };
    },
    reset() {
      buckets.clear();
    },
  };
}
