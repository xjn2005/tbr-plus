// Run after building with custom-protocol. The WebView initiates opening the
// book, so a completed index also checks that the embedded frontend loaded.
import { spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { setTimeout as wait } from 'node:timers/promises'

const profile = process.argv[2] ?? 'debug'
if (!['debug', 'release'].includes(profile)) throw new Error('Expected debug or release')
const executable = resolve(import.meta.dirname, '../src-tauri/target', profile, 'tbr-desktop.exe')
const book = resolve(import.meta.dirname, '../../../tests/fixtures/annotations.txt')
const dir = await mkdtemp(join(tmpdir(), 'tbr-smoke-'))
const app = spawn(executable, [book], {
  windowsHide: true,
  stdio: 'inherit',
  env: { ...process.env, TBR_DATA_DIR: dir, WEBVIEW2_USER_DATA_FOLDER: join(dir, 'webview') },
})
const closed = new Promise(resolve => app.once('close', resolve))
let failure
app.once('error', error => { failure = error })

function indexed() {
  let db
  try {
    db = new DatabaseSync(join(dir, 'tbr-plus.sqlite'), { readOnly: true })
    return db.prepare('select count(*) as n from library_index_state').get().n === 1
  } catch (error) {
    if (![5, 14].includes(error.errcode) && !error.message.includes('no such table')) throw error
    return false // SQLite may still be creating the file or the schema.
  } finally {
    db?.close()
  }
}

try {
  const deadline = Date.now() + 30_000
  while (!indexed()) {
    if (failure) throw failure
    if (app.exitCode !== null) throw new Error('Desktop exited with code ' + app.exitCode)
    if (Date.now() > deadline) throw new Error('Timed out waiting for the fixture to be indexed')
    await wait(250)
  }
  console.log('Tauri opened and indexed the fixture.')
} finally {
  if (app.pid && app.exitCode === null) app.kill()
  await closed
  await rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 150 })
}
