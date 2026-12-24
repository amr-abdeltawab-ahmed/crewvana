import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { loadEnv } from 'vite'
import { defineConfig } from 'vitest/config'

export default defineConfig(({ mode }) => {
  // The dev server passes the API on to the running app, on the port set in the project's .env.
  const app = `http://localhost:${loadEnv(mode, '..', 'HTTP_').HTTP_PORT ?? 8080}`
  return {
    plugins: [react(), tailwindcss()],
    // The content security policy allows files from this origin only, so nothing is inlined as data:.
    build: { assetsInlineLimit: 0 },
    test: { environment: 'jsdom', include: ['src/**/*.test.ts'] },
    server: { proxy: { '/api': app } },
  }
})
