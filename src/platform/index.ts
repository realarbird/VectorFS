import { detectRuntime } from './runtime';

export { fetchLiveMetar, type LiveMetar } from './metar';
export { publishSnapshot, subscribeSnapshots } from './snapshots';
export {
  attachTileHost,
  createTileTransport,
  createWorkerTileTransport,
  type TileHostTarget,
  type WorkerTileTransportOptions,
} from './tiles';

export interface NativeController {
  id: string;
  axes: number[];
  buttons: { value: number }[];
  connected: boolean;
}

const CONTROLLER_EVENT = 'vectorfs://controller';
const POPUP_FEATURES = 'popup,width=960,height=560';

export async function detachInstruments(): Promise<void> {
  const runtime = detectRuntime();
  if (runtime === 'tauri') {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('open_instruments');
    return;
  }
  if (runtime === 'capacitor')
    throw new Error(
      'The Android shell has a single display; detached instruments need the desktop or web build',
    );
  const url = new URL(location.href);
  url.search = '?instruments=1';
  url.hash = '';
  const popup = window.open(url.href, 'vectorfs-instruments', POPUP_FEATURES);
  if (!popup) throw new Error('The browser blocked the instrument window; allow pop-ups for this site');
  popup.focus();
}

/** Tauri streams gilrs state from Rust. Web and Android WebViews read pads through the Gamepad API in InputManager. */
export async function startNativeControllers(callback: (pad: NativeController) => void): Promise<() => void> {
  if (detectRuntime() !== 'tauri') return () => undefined;
  const [{ invoke }, { listen }] = await Promise.all([
    import('@tauri-apps/api/core'),
    import('@tauri-apps/api/event'),
  ]);
  const off = await listen<NativeController>(CONTROLLER_EVENT, (event) => callback(event.payload));
  try {
    await invoke('start_controllers');
  } catch (error) {
    off();
    throw error;
  }
  return () => {
    off();
    void invoke('stop_controllers').catch((error: unknown) =>
      console.error('[platform] controller stop failed', error),
    );
  };
}
