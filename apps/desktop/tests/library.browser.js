export default async page => {
  const tab = await page.context().newPage()
  try {
    await tab.setViewportSize({ width: 1120, height: 780 })
    await tab.addInitScript(() => {
      window.isTauri = true
      let revision = 0
      const history = ['山中来信.epub', '湖畔随笔.txt', '旅行手记.md'].map((title, key) => ({ title, key, chapter: 0, line: 2, favorite: false }))
      const chapter = n => ({
        title: '山中来信', heading: n ? '归途' : '初见', count: 2, toc_index: n,
        location: { chapter: n, line: 0, offset: 0 }, window: 0, windows: 1,
      })
      const note = { id: 1, chapter: 0, selection: { line: 0, start: 0, end_line: 0, end: 2 },
        quote: '山间', tags: ['风景'], note: '再读', color: 'green', pending: false, starred: false }
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: 'main' } },
        transformCallback() { return 1 },
        async invoke(command, args) {
          if (command === 'plugin:event|listen') return 1
          if (command === 'read_cover' && args.key === 0) {
            const canvas = document.createElement('canvas')
            canvas.width = 92
            canvas.height = 124
            const ctx = canvas.getContext('2d')
            ctx.fillStyle = '#34665f'
            ctx.fillRect(0, 0, 92, 124)
            ctx.fillStyle = '#ffeed2'
            ctx.font = '20px serif'
            for (const [i, c] of [...'山中来信'].entries()) ctx.fillText(c, 37, 33 + i * 21)
            return (await fetch(canvas.toDataURL())).arrayBuffer()
          }
          if (command === 'recent') return structuredClone(history)
          if (command === 'set_favorite') { history[args.key].favorite = args.favorite; return }
          if (command === 'search') {
            return [{ key: 0, chapter: 0, title: args.revision === revision ? '本书命中' : '书库命中', text: args.query }]
          }
          if (command === 'open_book') {
            if (args.source === 'initial') return null
            return { revision: ++revision, chapter: chapter(0), notes: [note],
              contents: ['初见', '归途'].map((title, index) => ({ title, index, level: 0 })) }
          }
          if (command === 'read_window') return [{ line: 0, offset: 0, styles: [], text: args.chapter ? '船已靠岸。' : '山间的雾渐渐散去。' }]
          if (command === 'go_contents') return chapter(args.index)
          if (command === 'navigate' && args.saveOnly) { window.saved = args.location; return }
          if (command === 'change_note' && args.change.action === 'pending') {
            note.pending = !note.pending
            return [note]
          }
          throw new Error('Unexpected command ' + command)
        },
      }
    })
    await tab.goto(page.url())
    await tab.getByText('湖畔随笔', { exact: true }).waitFor()
    await tab.locator('.binding img').evaluate(image => image.decode())
    if (process.env.READER_SCREENSHOTS) await tab.screenshot({ path: '../../output/playwright/bookshelf.png' })
    await tab.getByPlaceholder('筛选书名').fill('湖畔')
    if (await tab.locator('.open-recent').count() !== 1) throw new Error('Shelf filter failed')
    await tab.getByTitle('收藏本书').click()
    await tab.getByPlaceholder('筛选书名').fill('')
    await tab.getByRole('button', { name: '收藏', exact: true }).click()
    if (await tab.locator('.open-recent').count() !== 1) throw new Error('Favorites filter failed')
    await tab.getByLabel('书库排序').selectOption('title')
    await tab.getByTitle('列表视图').click()
    await tab.locator('.books.rows').waitFor()
    await tab.getByRole('button', { name: '继续阅读' }).click()
    await tab.locator('article').waitFor()
    await tab.getByTitle('阅读排版').click()
    await tab.getByText('暖纸', { exact: true }).click()
    await tab.locator('.shell.warm').waitFor()
    await tab.getByLabel('首行缩进').check()
    await tab.locator('article.indent').waitFor()
    if (process.env.READER_SCREENSHOTS) await tab.screenshot({ path: '../../output/playwright/typography.png' })
    await tab.getByText('重置排版').click()
    await tab.locator('article:not(.indent)').waitFor()
    await tab.getByTitle('阅读排版').click()
    await tab.keyboard.press('F8')
    await tab.locator('.immersive').waitFor()
    await tab.keyboard.press('Escape')
    await tab.keyboard.press('Control+f')
    const input = tab.getByPlaceholder('正文、批注或标签')
    await input.fill('阅读')
    await input.press('Enter')
    await tab.getByText('本书命中').waitFor()
    await tab.getByText('全部书籍').click()
    await input.press('Enter')
    await tab.getByText('书库命中').waitFor()
    await tab.getByTitle('收起侧栏').click()
    await tab.getByTitle('侧栏', { exact: true }).click()
    await tab.getByText('目录', { exact: true }).click()
    await tab.getByRole('button', { name: '归途' }).click()
    await tab.getByText('船已靠岸。').waitFor()
    await tab.getByTitle('本书批注').click()
    await tab.getByTitle('待整理').click()
    await tab.locator('[title="待整理"][aria-pressed="true"]').waitFor()
    await tab.getByText('待整理', { exact: true }).click()
    await tab.getByPlaceholder('筛选摘录、笔记和标签').fill('风景')
    await tab.locator('.quote').waitFor()
    await tab.setViewportSize({ width: 640, height: 480 })
    await tab.getByTitle('收起侧栏').click()
    await tab.getByTitle('返回书库', { exact: true }).click()
    await tab.locator('.books').waitFor()
    if (await tab.evaluate(() => window.saved?.chapter) !== 1) throw new Error('Return did not save')
    await tab.keyboard.press('Control+k')
    await tab.getByPlaceholder('正文、批注或标签').waitFor()
    return 'library passed'
  } finally {
    await tab.close()
  }
}
