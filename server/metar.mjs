// Same-origin METAR proxy for the Aviation Weather Center data API. Node built-ins only.

const UPSTREAM = 'https://aviationweather.gov/api/data/metar';
const STATION = /^[A-Z][A-Z0-9]{3}$/;
const USER_AGENT = 'VectorFS/0.1 METAR proxy';
const MAX_BODY_BYTES = 64 * 1024;
const MAX_RAW_LENGTH = 2048;
const MINUTE = 60_000;

const DEFAULTS = {
  freshMs: 5 * MINUTE,
  staleMs: 6 * 60 * MINUTE,
  failureBackoffMs: 30_000,
  timeoutMs: 8_000,
  maxStations: 512,
  upstreamPerMinute: 60,
  clientPerMinute: 30,
  maxClients: 4096,
};

export class MetarError extends Error {
  /** @param {string} message @param {number} status @param {number} [retryAfter] seconds */
  constructor(message, status, retryAfter) {
    super(message);
    this.name = 'MetarError';
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

export const isStation = (value) => typeof value === 'string' && STATION.test(value);

/** Reads at most MAX_BODY_BYTES so a misbehaving upstream cannot exhaust memory. */
async function readBody(response) {
  if (!response.body) return '';
  const reader = response.body.getReader();
  const chunks = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.byteLength;
    if (size > MAX_BODY_BYTES) {
      await reader.cancel();
      throw new MetarError('Weather service response too large', 502);
    }
    chunks.push(value);
  }
  return Buffer.concat(chunks).toString('utf8');
}

function observationTime(record) {
  const stamp = typeof record.obsTime === 'number' ? record.obsTime * 1000 : Date.parse(record.reportTime);
  return Number.isFinite(stamp) ? new Date(stamp).toISOString() : undefined;
}

/** Extracts the station's report; undefined means upstream has none, malformed payloads throw. */
export function parseUpstream(body, station) {
  if (body.trim() === '') return undefined;
  let records;
  try {
    records = JSON.parse(body);
  } catch {
    throw new MetarError('Weather service returned malformed data', 502);
  }
  if (!Array.isArray(records)) throw new MetarError('Weather service returned malformed data', 502);
  const record = records.find((item) => item?.icaoId === station);
  if (!record) return undefined;
  const raw = record.rawOb;
  const valid =
    typeof raw === 'string' &&
    raw.length <= MAX_RAW_LENGTH &&
    /^[\x20-\x7E]+$/.test(raw) &&
    raw.split(' ').includes(station);
  if (!valid) throw new MetarError('Weather service returned malformed data', 502);
  const observedAt = observationTime(record);
  return observedAt ? { raw, observedAt } : { raw };
}

/** Fixed-window limiter with a bounded key table; the oldest key is evicted when full. */
function createLimiter(limit, maxKeys, now) {
  const windows = new Map();
  return (key) => {
    const time = now();
    let window = windows.get(key);
    if (!window || time >= window.resetAt) {
      windows.delete(key);
      if (windows.size >= maxKeys) windows.delete(windows.keys().next().value);
      window = { count: 0, resetAt: time + MINUTE };
      windows.set(key, window);
    }
    window.count += 1;
    return window.count <= limit ? 0 : Math.max(1, Math.ceil((window.resetAt - time) / 1000));
  };
}

export function createMetarService(options = {}) {
  const config = { ...DEFAULTS, ...options };
  const fetcher = options.fetch ?? globalThis.fetch;
  const now = options.now ?? Date.now;
  const entries = new Map();
  const inflight = new Map();
  const upstreamLimit = createLimiter(config.upstreamPerMinute, 1, now);
  const clientLimit = createLimiter(config.clientPerMinute, config.maxClients, now);

  const remember = (station, entry) => {
    entries.delete(station);
    if (entries.size >= config.maxStations) entries.delete(entries.keys().next().value);
    entries.set(station, entry);
  };

  const present = (report, stale) => ({
    ...report.value,
    fetchedAt: new Date(report.fetchedAt).toISOString(),
    stale,
  });
  const usable = (entry, time) => entry?.report && time - entry.report.fetchedAt < config.staleMs;

  const request = async (station) => {
    const response = await fetcher(`${UPSTREAM}?ids=${station}&format=json`, {
      method: 'GET',
      headers: { accept: 'application/json', 'user-agent': USER_AGENT },
      redirect: 'error',
      signal: AbortSignal.timeout(config.timeoutMs),
    });
    if (response.status === 204) return undefined;
    if (!response.ok) throw new MetarError(`Weather service responded ${response.status}`, 502);
    return parseUpstream(await readBody(response), station);
  };

  const refresh = async (station, entry) => {
    const denied = upstreamLimit('upstream');
    if (denied > 0) {
      if (usable(entry, now())) return present(entry.report, true);
      throw new MetarError('Weather service budget exhausted', 503, denied);
    }
    let value;
    try {
      value = await request(station);
    } catch (error) {
      const time = now();
      const failure =
        error instanceof MetarError ? error : new MetarError('Weather service unreachable', 504);
      remember(station, { report: entry?.report, retryAt: time + config.failureBackoffMs, error: failure });
      if (usable(entry, time)) return present(entry.report, true);
      throw failure;
    }
    const time = now();
    if (value === undefined) {
      const missing = new MetarError(`No current METAR for ${station}`, 404);
      remember(station, { report: entry?.report, retryAt: time + config.freshMs, error: missing });
      if (usable(entry, time)) return present(entry.report, true);
      throw missing;
    }
    const report = { value, fetchedAt: time };
    remember(station, { report, retryAt: time + config.freshMs });
    return present(report, false);
  };

  const fetchMetar = async (station) => {
    if (!isStation(station)) throw new MetarError('Station must be a four character ICAO identifier', 400);
    const time = now();
    const entry = entries.get(station);
    if (entry && time < entry.retryAt) {
      if (entry.report && time - entry.report.fetchedAt < config.freshMs) return present(entry.report, false);
      if (usable(entry, time)) return present(entry.report, true);
      if (entry.error) throw entry.error;
    }
    const pending = inflight.get(station);
    if (pending) return pending;
    const task = refresh(station, entry).finally(() => inflight.delete(station));
    inflight.set(station, task);
    return task;
  };

  const handleMetar = async (req, res) => {
    const respond = (status, payload, headers = {}) => {
      const body = JSON.stringify(payload);
      res.writeHead(status, {
        'content-type': 'application/json; charset=utf-8',
        'content-length': Buffer.byteLength(body),
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
        ...headers,
      });
      res.end(req.method === 'HEAD' ? undefined : body);
    };
    try {
      if (req.method !== 'GET' && req.method !== 'HEAD') {
        respond(405, { error: 'Method not allowed' }, { allow: 'GET, HEAD' });
        return;
      }
      const retryAfter = clientLimit(req.socket?.remoteAddress ?? 'unknown');
      if (retryAfter > 0) {
        respond(429, { error: 'Too many weather requests' }, { 'retry-after': String(retryAfter) });
        return;
      }
      let stations;
      try {
        stations = new URL(req.url ?? '/', 'http://localhost').searchParams.getAll('station');
      } catch {
        stations = [];
      }
      if (stations.length !== 1 || !isStation(stations[0])) {
        respond(400, { error: 'Station must be a four character ICAO identifier' });
        return;
      }
      respond(200, await fetchMetar(stations[0]));
    } catch (error) {
      const known = error instanceof MetarError;
      if (!known) console.error('[metar]', error);
      const headers = known && error.retryAfter ? { 'retry-after': String(error.retryAfter) } : {};
      if (!res.headersSent)
        respond(
          known ? error.status : 500,
          { error: known ? error.message : 'Weather proxy failed' },
          headers,
        );
      else res.destroy();
    }
  };

  return { fetchMetar, handleMetar };
}

const service = createMetarService();
export const fetchMetar = service.fetchMetar;
export const handleMetar = service.handleMetar;
