import type { IncomingMessage, ServerResponse } from 'node:http';

export interface MetarReport {
  raw: string;
  observedAt?: string;
  fetchedAt: string;
  stale: boolean;
}

export interface MetarServiceOptions {
  fetch?: typeof globalThis.fetch;
  now?: () => number;
  freshMs?: number;
  staleMs?: number;
  failureBackoffMs?: number;
  timeoutMs?: number;
  maxStations?: number;
  upstreamPerMinute?: number;
  clientPerMinute?: number;
  maxClients?: number;
}

export class MetarError extends Error {
  constructor(message: string, status: number, retryAfter?: number);
  readonly status: number;
  readonly retryAfter: number | undefined;
}

export interface MetarService {
  fetchMetar(station: string): Promise<MetarReport>;
  handleMetar(req: IncomingMessage, res: ServerResponse): Promise<void>;
}

export function isStation(value: unknown): value is string;
export function parseUpstream(
  body: string,
  station: string,
): { raw: string; observedAt?: string } | undefined;
export function createMetarService(options?: MetarServiceOptions): MetarService;
export const fetchMetar: MetarService['fetchMetar'];
export const handleMetar: MetarService['handleMetar'];
