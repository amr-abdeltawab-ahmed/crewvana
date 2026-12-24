import { defineConfig, devices } from '@playwright/test'

// One flow against a running, freshly seeded stack. See the `e2e` service in docker-compose.yml.
export default defineConfig({
  testDir: 'e2e',
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  use: { ...devices['Desktop Chrome'], baseURL: process.env.E2E_BASE_URL ?? 'http://localhost:8080', locale: 'en-US' },
})
