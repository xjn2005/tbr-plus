import { test } from 'node:test'
import assert from 'node:assert/strict'
import { charOffset, segments } from '../src/positions.ts'

test('DOM code units become Rust character offsets', () => {
  assert.equal(charOffset('甲𠮷🙂文', 5), 3)
  assert.equal(charOffset('a\u0301b', 2), 2)
})
test('overlapping and multiline highlights keep the original text', () => {
  const marks = [
    { selection: { line: 0, start: 1, end_line: 1, end: 2 }, color: 'yellow' },
    { selection: { line: 0, start: 2, end_line: 0, end: 3 }, color: 'red' },
  ]
  assert.deepEqual(segments('一𠮷🙂文', 0, marks).map(s => [s.text, s.color]), [
    ['一', undefined], ['𠮷', 'yellow'], ['🙂', 'red'], ['文', 'yellow'],
  ])
  assert.equal(segments('第二行', 1, marks)[0].text, '第二')
  assert.deepEqual(segments('正文', 2, marks), [{ text: '正文' }])
})
