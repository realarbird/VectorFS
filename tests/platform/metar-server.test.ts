import type { IncomingMessage, ServerResponse } from 'node:http';
import type { Socket } from 'node:net';
import { describe, expect, it } from 'vitest';
import { createMetarService, isStation, MetarError, parseUpstream } from '../../server/metar.mjs';

interface MockResult {
  status: number;
  headers: Record<string, string>;
  body: string;
}

async function callHandler(
  handler: (req: IncomingMessage, res: ServerResponse) => Promise<void>,
  options: { method?: string; url?: string; remoteAddress?: string },
): Promise<MockResult> {
  const chunks: Buffer[] = [];
  let status = 200;
  let headers: Record<string, string> = {};

  const req = {
    method: options.method ?? 'GET',
    url: options.url ?? '/api/metar?station=KBOS',
    headers: {},
    socket: { remoteAddress: options.remoteAddress ?? '127.0.0.1' } as Socket,
  } as unknown as IncomingMessage;

  const res: {
    headersSent: boolean;
    writeHead: (code: number, hdrs?: Record<string, string | number>) => unknown;
    end: (chunk?: string | Buffer) => unknown;
    destroy: () => unknown;
  } = {
    headersSent: false,
    writeHead(code: number, hdrs?: Record<string, string | number>) {
      status = code;
      this.headersSent = true;
      headers = Object.fromEntries(Object.entries(hdrs ?? {}).map(([k, v]) => [k.toLowerCase(), String(v)]));
      return this;
    },
    end(chunk?: string | Buffer) {
      if (chunk !== undefined) {
        chunks.push(typeof chunk === 'string' ? Buffer.from(chunk) : chunk);
      }
      return this;
    },
    destroy() {
      return this;
    },
  };

  await handler(req, res as unknown as ServerResponse);
  return { status, headers, body: Buffer.concat(chunks).toString('utf8') };
}

function jsonResponse(payload: unknown, status = 200): Response {
  return new Response(typeof payload === 'string' ? payload : JSON.stringify(payload), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

describe('METAR proxy station validation and upstream parsing', () => {
  it('accepts four-character ICAO identifiers starting with a letter and rejects unsafe inputs', () => {
    expect(isStation('KBOS')).toBe(true);
    expect(isStation('EGLL')).toBe(true);
    expect(isStation('K1V4')).toBe(true);

    for (const invalid of ['', 'KBO', 'KBOSX', 'kbos', '1BOS', 'KB-S', '../X', 'KBOS&x=1', null, 1234]) {
      expect(isStation(invalid)).toBe(false);
    }
  });

  it('extracts matching station observations and rejects malformed or mismatched upstream payloads', () => {
    expect(parseUpstream('', 'KBOS')).toBeUndefined();
    expect(parseUpstream('   ', 'KBOS')).toBeUndefined();
    expect(
      parseUpstream(
        JSON.stringify([{ icaoId: 'KJFK', rawOb: 'METAR KJFK 011651Z 18010KT 10SM CLR' }]),
        'KBOS',
      ),
    ).toBeUndefined();

    const fromEpoch = parseUpstream(
      JSON.stringify([
        { icaoId: 'KBOS', rawOb: 'METAR KBOS 011654Z 27012KT 10SM FEW040 14/04 A3002', obsTime: 1793552040 },
      ]),
      'KBOS',
    );
    expect(fromEpoch).toEqual({
      raw: 'METAR KBOS 011654Z 27012KT 10SM FEW040 14/04 A3002',
      observedAt: new Date(1793552040 * 1000).toISOString(),
    });

    const fromReportTime = parseUpstream(
      JSON.stringify([
        { icaoId: 'KJAC', rawOb: 'KJAC 011653Z 21008KT 10SM CLR', reportTime: '2026-11-01T16:53:00Z' },
      ]),
      'KJAC',
    );
    expect(fromReportTime).toEqual({
      raw: 'KJAC 011653Z 21008KT 10SM CLR',
      observedAt: '2026-11-01T16:53:00.000Z',
    });

    expect(() => parseUpstream('{not-json', 'KBOS')).toThrowError(MetarError);
    expect(() => parseUpstream('{"icaoId":"KBOS"}', 'KBOS')).toThrowError(MetarError);
    expect(() =>
      parseUpstream(JSON.stringify([{ icaoId: 'KBOS', rawOb: 'METAR KJFK 011654Z 27012KT' }]), 'KBOS'),
    ).toThrowError(MetarError);
    expect(() =>
      parseUpstream(JSON.stringify([{ icaoId: 'KBOS', rawOb: 'KBOS 011654Z \u0007' }]), 'KBOS'),
    ).toThrowError(MetarError);
    expect(() =>
      parseUpstream(JSON.stringify([{ icaoId: 'KBOS', rawOb: `KBOS ${'A'.repeat(2050)}` }]), 'KBOS'),
    ).toThrowError(MetarError);
  });
});

describe('METAR service caching, stale fallback, backoff, timeout and rate limiting', () => {
  it('serves fresh cache, deduplicates concurrent requests, and falls back to stale cache on failure', async () => {
    let clock = 1_000_000;
    let calls = 0;
    let mode: 'ok' | 'fail' | 'no-content' = 'ok';

    const service = createMetarService({
      now: () => clock,
      freshMs: 60_000,
      staleMs: 600_000,
      failureBackoffMs: 15_000,
      fetch: async () => {
        calls += 1;
        await Promise.resolve();
        if (mode === 'fail') throw new TypeError('network down');
        if (mode === 'no-content') return new Response(null, { status: 204 });
        return jsonResponse([
          {
            icaoId: 'KBOS',
            rawOb: 'METAR KBOS 011654Z 28014KT 10SM SCT045 13/03 A3005',
            obsTime: 1793552040,
          },
        ]);
      },
    });

    const [first, second] = await Promise.all([service.fetchMetar('KBOS'), service.fetchMetar('KBOS')]);
    expect(calls).toBe(1);
    expect(first.stale).toBe(false);
    expect(second).toEqual(first);

    // Within fresh window: no additional upstream call
    clock += 30_000;
    const cached = await service.fetchMetar('KBOS');
    expect(calls).toBe(1);
    expect(cached.stale).toBe(false);

    // Past fresh window with upstream failure: returns stale report and enters backoff
    clock += 40_000;
    mode = 'fail';
    const stale = await service.fetchMetar('KBOS');
    expect(calls).toBe(2);
    expect(stale.stale).toBe(true);
    expect(stale.raw).toBe(first.raw);

    // During backoff window: returns stale without hitting upstream again
    clock += 5_000;
    const duringBackoff = await service.fetchMetar('KBOS');
    expect(calls).toBe(2);
    expect(duringBackoff.stale).toBe(true);

    // Past stale window when upstream still fails: surfaces 504 error
    clock += 600_000;
    await expect(service.fetchMetar('KBOS')).rejects.toMatchObject({ status: 504 });
  });

  it('rejects oversized upstream payloads and enforces upstream and per-client rate budgets', async () => {
    let clock = 2_000_000;
    const hugeService = createMetarService({
      now: () => clock,
      fetch: async () => new Response('x'.repeat(70 * 1024), { status: 200 }),
    });
    await expect(hugeService.fetchMetar('KBOS')).rejects.toMatchObject({
      status: 502,
      message: 'Weather service response too large',
    });

    const limited = createMetarService({
      now: () => clock,
      upstreamPerMinute: 1,
      clientPerMinute: 2,
      fetch: async (input) => {
        const station = new URL(String(input)).searchParams.get('ids') ?? 'KBOS';
        return jsonResponse([{ icaoId: station, rawOb: `METAR ${station} 011654Z 24008KT 10SM CLR` }]);
      },
    });

    const okRes = await callHandler(limited.handleMetar, { url: '/api/metar?station=KBOS' });
    expect(okRes.status).toBe(200);
    expect(JSON.parse(okRes.body).raw).toContain('KBOS');

    // Second distinct station hits upstreamPerMinute=1 budget -> 503 with Retry-After
    const budgetRes = await callHandler(limited.handleMetar, { url: '/api/metar?station=KJFK' });
    expect(budgetRes.status).toBe(503);
    expect(Number(budgetRes.headers['retry-after'])).toBeGreaterThan(0);

    // Third call from same client hits clientPerMinute=2 -> 429 with Retry-After
    const clientRes = await callHandler(limited.handleMetar, { url: '/api/metar?station=KBOS' });
    expect(clientRes.status).toBe(429);
    expect(Number(clientRes.headers['retry-after'])).toBeGreaterThan(0);

    // Advance 61s: rate windows reset
    clock += 61_000;
    const afterReset = await callHandler(limited.handleMetar, { url: '/api/metar?station=KJFK' });
    expect(afterReset.status).toBe(200);
  });

  it('enforces HTTP methods, single valid station parameter, HEAD semantics, and timeout errors', async () => {
    const timeoutService = createMetarService({
      timeoutMs: 25,
      fetch: async (_url, init) =>
        new Promise<Response>((_resolve, reject) => {
          init?.signal?.addEventListener('abort', () => reject(init.signal?.reason), { once: true });
        }),
    });

    const timedOut = await callHandler(timeoutService.handleMetar, { url: '/api/metar?station=KBOS' });
    expect(timedOut.status).toBe(504);

    const service = createMetarService({
      fetch: async () => jsonResponse([{ icaoId: 'KBOS', rawOb: 'METAR KBOS 011654Z 18005KT 10SM CLR' }]),
    });

    const post = await callHandler(service.handleMetar, { method: 'POST', url: '/api/metar?station=KBOS' });
    expect(post.status).toBe(405);
    expect(post.headers.allow).toBe('GET, HEAD');

    const duplicate = await callHandler(service.handleMetar, { url: '/api/metar?station=KBOS&station=KJFK' });
    expect(duplicate.status).toBe(400);

    const invalid = await callHandler(service.handleMetar, { url: '/api/metar?station=bad' });
    expect(invalid.status).toBe(400);

    const head = await callHandler(service.handleMetar, { method: 'HEAD', url: '/api/metar?station=KBOS' });
    expect(head.status).toBe(200);
    expect(head.body).toBe('');
    expect(Number(head.headers['content-length'])).toBeGreaterThan(10);
  });
});
