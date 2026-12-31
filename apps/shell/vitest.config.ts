import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    include: ['tests/**/*.test.ts'],
    environment: 'node',
    testTimeout: 20000,
    // the command log in the home folder is the user's record of what an agent did
    env: { DTOFFICE_AUDIT_LOG: 'off' },
  },
})
