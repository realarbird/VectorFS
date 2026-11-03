import { detectRuntime } from './runtime';

export interface LiveMetar {
  raw: string;
  observedAt?: string;
  fetchedAt: string;
  stale: boolean;
}

interface CachedMetar {
  raw: string;
  observedAt?: string;
  fetchedAt: string;
}
interface AwcRecord {
  icaoId?: unknown;
  rawOb?: unknown;
  obsTime?: unknown;
  reportTime?: unknown;
}

const STATION = /^[A-Z][A-Z0-9]{3}$/;
const AWC_ENDPOINT = 'https://aviationweather.gov/api/data/metar';
const MAX_RAW_LENGTH = 2048;
const PRINTABLE_ASCII = /^[\x20-\x7E]+$/;
const FETCH_TIMEOUT_MS = 12_000;
const FRESH_MS = 5 * 60_000;
const STALE_MS = 6 * 3_600_000;
const STORAGE_PREFIX = 'vectorfs.metar.';

export function assertStation(station: string): void {
  if (!STATION.test(station)) throw new Error(`Invalid ICAO station: ${station}`);
}

function isLiveMetar(value: unknown): value is LiveMetar {
  if (typeof value !== 'object' || value === null) return false;
  const report = value as Partial<LiveMetar>;
  return (
    typeof report.raw === 'string' &&
    report.raw.length > 0 &&
    typeof report.fetchedAt === 'string' &&
    typeof report.stale === 'boolean' &&
    (report.observedAt === undefined || typeof report.observedAt === 'string')
  );
}

async function fetchFromServer(station: string): Promise<LiveMetar> {
  const response = await fetch(`/api/metar?station=${station}`, {
    signal: AbortSignal.timeout(FETCH_TIMEOUT_MS),
    headers: { accept: 'application/json' },
  });
  const body: unknown = await response.json().catch(() => undefined);
  if (!response.ok) {
    const message = (body as { error?: unknown } | undefined)?.error;
    throw new Error(typeof message === 'string' ? message : `Weather endpoint HTTP ${response.status}`);
  }
  if (!isLiveMetar(body)) throw new Error('Weather endpoint returned malformed data');
  return body;
}

async function fetchFromTauri(station: string): Promise<LiveMetar> {
  const { invoke } = await import('@tauri-apps/api/core');
  const report = await invoke<unknown>('fetch_metar', { station });
  if (!isLiveMetar(report)) throw new Error('Native weather command returned malformed data');
  return report;
}

/** Reads the matching record of an Aviation Weather Center METAR response. */
export function parseAwcRecords(data: unknown, station: string, fetchedAt: string): CachedMetar | undefined {
  const records = typeof data === 'string' ? (data.trim() === '' ? [] : (JSON.parse(data) as unknown)) : data;
  if (records === null || records === undefined) return undefined;
  if (!Array.isArray(records)) throw new Error('Weather service returned malformed data');
  const record = (records as AwcRecord[]).find((item) => item?.icaoId === station);
  if (!record) return undefined;
  const raw = record.rawOb;
  if (
    typeof raw !== 'string' ||
    raw.length > MAX_RAW_LENGTH ||
    !PRINTABLE_ASCII.test(raw) ||
    !raw.split(' ').includes(station)
  ) {
    throw new Error('Weather service returned malformed data');
  }
  const stamp =
    typeof record.obsTime === 'number' ? record.obsTime * 1000 : Date.parse(String(record.reportTime));
  return Number.isFinite(stamp)
    ? { raw, observedAt: new Date(stamp).toISOString(), fetchedAt }
    : { raw, fetchedAt };
}

function readCache(station: string): CachedMetar | undefined {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(STORAGE_PREFIX + station) ?? 'null');
    return isLiveMetar({ ...(stored as object), stale: false }) ? (stored as CachedMetar) : undefined;
  } catch {
    return undefined;
  }
}

/** Android shell path: CapacitorHttp bypasses WebView CORS, with a persisted cache in place of the server's. */
async function fetchFromCapacitor(station: string): Promise<LiveMetar> {
  const cached = readCache(station);
  const age = cached ? Date.now() - Date.parse(cached.fetchedAt) : Number.POSITIVE_INFINITY;
  if (cached && age < FRESH_MS) return { ...cached, stale: false };
  try {
    const { CapacitorHttp } = await import('@capacitor/core');
    const response = await CapacitorHttp.get({
      url: AWC_ENDPOINT,
      params: { ids: station, format: 'json' },
      headers: { Accept: 'application/json' },
      connectTimeout: FETCH_TIMEOUT_MS,
      readTimeout: FETCH_TIMEOUT_MS,
      responseType: 'json',
    });
    if (response.status !== 200 && response.status !== 204)
      throw new Error(`Weather service HTTP ${response.status}`);
    const report =
      response.status === 204 ? undefined : parseAwcRecords(response.data, station, new Date().toISOString());
    if (!report) throw new Error(`No current METAR for ${station}`);
    localStorage.setItem(STORAGE_PREFIX + station, JSON.stringify(report));
    return { ...report, stale: false };
  } catch (error) {
    if (cached && age < STALE_MS) return { ...cached, stale: true };
    throw error;
  }
}

export async function fetchLiveMetar(station: string): Promise<LiveMetar> {
  assertStation(station);
  const runtime = detectRuntime();
  if (runtime === 'tauri') return fetchFromTauri(station);
  if (runtime === 'capacitor') return fetchFromCapacitor(station);
  return fetchFromServer(station);
}
