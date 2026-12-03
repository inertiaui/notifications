import { randomBytes } from 'node:crypto'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { defineConfig, devices } from '@playwright/test'

// Runs the demo app on a fresh SQLite database, with the Vue bundle that frontend/build.mjs built. The
// tests fail when the app logs a warning or an error, which server-errors.ts reads from storage/logs.
const url = 'http://127.0.0.1:8123'
const database = join(tmpdir(), 'inertiaui-notifications-browser.sqlite')
const app = 'cargo run --locked --quiet --features demo --'

export default defineConfig({
    testDir: '.',
    outputDir: 'test-results',
    fullyParallel: true,
    forbidOnly: !!process.env.CI,
    globalTeardown: './server-errors.ts',
    reporter: process.env.CI ? [['github'], ['list']] : 'list',
    use: {
        baseURL: url,
        trace: 'retain-on-failure',
    },
    projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
    webServer: {
        command: `rm -rf ${database}* storage/logs && ${app} migrate && ${app} serve --host 127.0.0.1 --port 8123`,
        cwd: '..',
        url,
        reuseExistingServer: !process.env.CI,
        timeout: 300_000,
        env: {
            APP_ENV: 'local',
            APP_KEY: `base64:${randomBytes(32).toString('base64')}`,
            APP_URL: url,
            DATABASE_URL: `sqlite://${database}?mode=rwc`,
            LOG_CHANNEL: 'stderr,daily',
            LOG_DAILY_LEVEL: 'warn',
            QUEUE_CONNECTION: 'sync',
        },
    },
})
