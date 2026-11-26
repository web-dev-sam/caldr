import { defineConfig } from 'vite'

import { foldkit } from '@foldkit/vite-plugin'
import tailwindcss from '@tailwindcss/vite'

// Set by `tauri android dev` to the machine's LAN address, so the device can reach the dev server.
const tauriDevHost = process.env['TAURI_DEV_HOST']

export default defineConfig({
  plugins: [tailwindcss(), foldkit()],
  // `@/` (components installed from the foldcn registry) comes from tsconfig.json's `paths`.
  resolve: { tsconfigPaths: true },
  optimizeDeps: {
    entries: ['src/entry.ts'],
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: tauriDevHost ?? false,
    hmr: tauriDevHost
      ? { protocol: 'ws', host: tauriDevHost, port: 1421 }
      : undefined,
  },
})
