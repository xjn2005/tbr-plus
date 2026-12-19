import { test } from 'node:test'
import assert from 'node:assert/strict'
import { charOffset, parts, segments } from '../src/positions.ts'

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

test('a continued line uses absolute character anchors and window-local styles', () => {
  const row = { line: 6, offset: 12288, text: '𠮷甲图乙', styles: [
    { start: 0, end: 4, kind: 'font', value: 0 },
    { start: 2, end: 3, kind: 'image', value: 0 },
    { start: 1, end: 4, kind: 'em', value: 0 },
  ] }
  const marks = [
    { selection: { line: 6, start: 0, end_line: 6, end: 20 }, color: 'red' },
    { selection: { line: 6, start: 12287, end_line: 6, end: 12290 }, color: 'green' },
  ]
  const spans = parts(row, marks)
  assert.deepEqual(spans.map(s => [s.offset, s.text, s.color]), [
    [12288, '𠮷', 'green'], [12289, '甲', 'green'], [12290, '图', undefined], [12291, '乙', undefined],
  ])
  assert.ok(spans.every(s => s.font === 0))
  assert.ok(spans[2].image)
  assert.deepEqual(spans[3].classes, ['book-em'])
})
