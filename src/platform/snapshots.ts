import type { SimulationSnapshot } from '../physics/types';
import { detectRuntime } from './runtime';

type BusMessage = { type: 'subscribe' } | { type: 'snapshot'; snapshot: SimulationSnapshot };

interface Bus {
  post(message: BusMessage): void;
  listen(receive: (message: BusMessage) => void): Promise<() => void>;
  close?(): void;
}

const CHANNEL = 'vectorfs:instruments';
const TAURI_EVENT = 'vectorfs://instruments';
const PUBLISH_INTERVAL_MS = 33;
const SUBSCRIBE_INTERVAL_MS = 2000;
const SUBSCRIBER_TIMEOUT_MS = 5000;

const browserBus = (): Bus => {
  const sender = new BroadcastChannel(CHANNEL);
  return {
    post: (message) => sender.postMessage(message),
    listen: async (receive) => {
      const channel = new BroadcastChannel(CHANNEL);
      channel.onmessage = (event: MessageEvent<BusMessage>) => receive(event.data);
      return () => channel.close();
    },
    close: () => sender.close(),
  };
};

/** Tauri events travel as JSON, which would turn invalid-terrain NaN sensor values into null. */
export const encodeMessage = (message: BusMessage): string =>
  JSON.stringify(message, (_key, value: unknown) =>
    typeof value === 'number' && !Number.isFinite(value) ? `#${value}` : value,
  );
export const decodeMessage = (text: string): BusMessage =>
  JSON.parse(text, (_key, value: unknown) =>
    value === '#NaN' || value === '#Infinity' || value === '#-Infinity'
      ? Number((value as string).slice(1))
      : value,
  ) as BusMessage;

const tauriBus = (): Bus => {
  const events = import('@tauri-apps/api/event');
  return {
    post: (message) =>
      void events
        .then(({ emit }) => emit(TAURI_EVENT, encodeMessage(message)))
        .catch((error: unknown) => console.error('[platform] instrument event failed', error)),
    listen: async (receive) => {
      const { listen } = await events;
      return listen<string>(TAURI_EVENT, (event) => receive(decodeMessage(event.payload)));
    },
  };
};

const createBus = (): Bus | undefined => {
  if (detectRuntime() === 'tauri') return tauriBus();
  return typeof BroadcastChannel === 'undefined' ? undefined : browserBus();
};

let publisher: Bus | undefined;
let publisherUnlisten: (() => void) | undefined;
let latest: SimulationSnapshot | undefined;
let lastPublish = Number.NEGATIVE_INFINITY;
let subscriberSeen = Number.NEGATIVE_INFINITY;

/** Resets the singleton publisher link; used on teardown and in isolated transport tests. */
export function resetSnapshotLink(): void {
  publisherUnlisten?.();
  publisherUnlisten = undefined;
  publisher?.close?.();
  publisher = undefined;
  latest = undefined;
  lastPublish = Number.NEGATIVE_INFINITY;
  subscriberSeen = Number.NEGATIVE_INFINITY;
}

/** Called on every simulation frame: stays silent until a detached window announces itself. */
export function publishSnapshot(snapshot: SimulationSnapshot): void {
  latest = snapshot;
  if (!publisher) {
    const active = createBus();
    publisher = active;
    void active
      ?.listen((message) => {
        if (publisher !== active || message.type !== 'subscribe') return;
        subscriberSeen = performance.now();
        if (latest) active.post({ type: 'snapshot', snapshot: latest });
      })
      .then((off) => {
        if (publisher === active) publisherUnlisten = off;
        else off();
      })
      .catch((error: unknown) => console.error('[platform] instrument link failed', error));
  }
  const now = performance.now();
  if (now - subscriberSeen > SUBSCRIBER_TIMEOUT_MS || now - lastPublish < PUBLISH_INTERVAL_MS) return;
  lastPublish = now;
  publisher?.post({ type: 'snapshot', snapshot });
}

export async function subscribeSnapshots(
  callback: (snapshot: SimulationSnapshot) => void,
): Promise<() => void> {
  const bus = createBus();
  if (!bus) throw new Error('Instrument link requires BroadcastChannel support');
  const off = await bus.listen((message) => {
    if (message.type === 'snapshot') callback(message.snapshot);
  });
  bus.post({ type: 'subscribe' });
  const timer = setInterval(() => bus.post({ type: 'subscribe' }), SUBSCRIBE_INTERVAL_MS);
  return () => {
    clearInterval(timer);
    off();
    bus.close?.();
  };
}
