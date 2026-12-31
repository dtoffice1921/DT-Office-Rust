import config from './e2e/playwright.config'

/**
 * `npx playwright test e2e/x.spec.ts` from the repo root looks for a config
 * here. Without one it ran several app windows at once, which take the focus
 * from each other, and wrote to the user's real command log.
 */
export default {
  ...config,
  testDir: './e2e',
  outputDir: './e2e/test-results',
  reporter: [['list']],
}
