import type { CapacitorConfig } from '@capacitor/cli';

const config: CapacitorConfig = {
  appId: 'dev.vectorfs.simulator',
  appName: 'VectorFS',
  webDir: 'dist',
  android: { allowMixedContent: false, webContentsDebuggingEnabled: false },
};

export default config;
