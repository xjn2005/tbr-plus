import { test } from 'node:test'
import { chromium } from 'playwright-core'
import { preview } from 'vite'
import library from './library.browser.js'
import reading from './reading.browser.js'

test('Desktop reader', { timeout: 90_000 }, async t => {
  const server = await preview({
    preview: { host: '127.0.0.1', port: 0, strictPort: false },
  })
  t.after(() => server.httpServer.close())
  const browser = await chromium.launch({
    channel: process.env.BROWSER_CHANNEL || (process.platform === 'win32' ? 'msedge' : 'chrome'),
  })
  t.after(() => browser.close())
  for (const scenario of [library, reading]) {
    await t.test(scenario === library ? 'Bookshelf and navigation' : 'Pagination and recovery', async test => {
      const context = await browser.newContext()
      test.after(() => context.close())
      context.setDefaultTimeout(20_000)
      const page = await context.newPage()
      await page.goto(server.resolvedUrls.local[0])
      await scenario(page)
    })
  }
})
