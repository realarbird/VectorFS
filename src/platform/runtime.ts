export type Runtime = 'tauri' | 'capacitor' | 'web';

interface CapacitorGlobal {
  isNativePlatform?: () => boolean;
}

/** Probes globals only, so this module loads in workers and in the plain web build. */
export function detectRuntime(): Runtime {
  const scope = globalThis as { __TAURI_INTERNALS__?: unknown; Capacitor?: CapacitorGlobal };
  if (scope.__TAURI_INTERNALS__ !== undefined) return 'tauri';
  if (scope.Capacitor?.isNativePlatform?.() === true) return 'capacitor';
  return 'web';
}
