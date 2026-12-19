// Run via playwright-cli run-code against the local Vite page. Use real
// layout and Vue rendering, replacing only the native Tauri IPC boundary.
async page => {
  const check = (condition, message) => { if (!condition) throw new Error(message) }
  await page.setViewportSize({ width: 929, height: 673 })
  await page.addInitScript(() => {
    window.isTauri = true
    const callbacks = []
    const events = {}
    window.requestClose = () => callbacks[events['tauri://close-requested']]({})
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' } },
      transformCallback(fn) { return callbacks.push(fn) - 1 },
      async invoke(command, args) {
        if (command === 'plugin:event|listen') return events[args.event] = args.handler
        if (command === 'recent') return []
        if (command === 'open_book') {
          const location = JSON.parse(sessionStorage.location || 'null') ?? { chapter: 0, line: 0, offset: 0 }
          const chapter = { title: '分段测试', count: 1, location, window: location.line, windows: 10 }
          return { revision: 1, chapter, notes: [] }
        }
        if (command === 'read_window') {
          return [{ line: args.index, offset: 0, text: '甲𠮷乙丙丁'.repeat(2200), styles: [] }]
        }
        if (command === 'navigate' && args.saveOnly) {
          await new Promise(resolve => setTimeout(resolve, 40))
          if (window.failSave) throw new Error('write failed')
          sessionStorage.location = JSON.stringify(args.location)
          return
        }
        if (command === 'plugin:window|destroy') {
          window.destroyedAt = JSON.parse(sessionStorage.location)
          return
        }
        throw new Error('Unexpected command ' + command)
      },
    }
  })
  await page.evaluate(() => {
    sessionStorage.removeItem('location')
    localStorage.paged = localStorage.vertical = 'false'
    localStorage.size = '21'
  })
  await page.reload()
  const view = page.locator('article')
  const waitForWindow = i => page.locator('[data-window="' + i + '"]').waitFor()
  await waitForWindow(1)
  for (let i = 2; i <= 5; ++i) {
    await view.evaluate(el => { el.scrollTop = el.scrollHeight })
    await waitForWindow(i)
    check(await view.locator('[data-window]').count() === 3, 'Window count must remain bounded')
  }
  await view.evaluate(el => { el.scrollTop = 0 })
  await waitForWindow(2)
  check(await view.evaluate(el => el.scrollTop > 0), 'Prepending must preserve the visible text')

  async function layout(name) {
    const button = page.getByTitle('阅读排版')
    await button.click()
    await page.getByText(name, { exact: true }).click()
    await button.click()
    await view.focus()
  }
  await layout('分页')
  const current = () => page.locator('footer').innerText()
  check(await view.locator('[data-window]').count() === 1, 'Pagination must load one window')
  for (let i = 0; i < 8; ++i) await page.keyboard.press('PageDown')
  check((await current()).includes('本段 9 /'), 'PageDown should advance by one column')
  await layout('竖排')
  check(await view.evaluate(el => el.scrollTop > 0), 'Reflow must keep the current text visible')
  await page.keyboard.press('PageDown')
  const last = await current()
  const saved = await page.evaluate(async () => {
    await window.requestClose()
    return window.destroyedAt
  })
  check(saved.line === 3 && saved.offset > 0, 'Close must wait for the actual visible character')
  await page.reload()
  await waitForWindow(saved.line)
  check(await current() === last, 'Reopening should restore the same page')
  await page.evaluate(async () => {
    window.failSave = true
    await window.requestClose()
  })
  check(!await page.evaluate(() => window.destroyedAt), 'Failed saves must cancel closing')
  await page.getByText(/进度保存失败/).waitFor()
  await page.evaluate(async () => {
    window.failSave = false
    await window.requestClose()
  })
  check(await page.evaluate(() => window.destroyedAt?.offset) === saved.offset, 'Retry should succeed')
  return { saved, last }
}
