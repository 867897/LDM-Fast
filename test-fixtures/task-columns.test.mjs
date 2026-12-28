import assert from 'node:assert/strict'
import { columnKeys, columnMinimums, fitColumns, resizeAdjacentColumns } from '../src/task-columns.js'

for (const tableWidth of [600, 700, 878, 1200]) {
  const available = tableWidth - 70
  const widths = fitColumns(available)
  assert.equal(columnKeys.reduce((sum, key) => sum + widths[key], 0), available)
  for (const key of columnKeys) assert.ok(widths[key] >= columnMinimums[key], `${key} at ${tableWidth}px`)
  for (const key of columnKeys.slice(0, -1)) {
    const next = columnKeys[columnKeys.indexOf(key) + 1]
    for (const delta of [-10000, 10000]) {
      const resized = resizeAdjacentColumns(widths, key, delta)
      assert.equal(columnKeys.reduce((sum, name) => sum + resized[name], 0), available)
      assert.ok(resized[key] >= columnMinimums[key])
      assert.ok(resized[next] >= columnMinimums[next])
    }
  }
}

const customized = resizeAdjacentColumns(fitColumns(808), 'name', 45)
const narrower = fitColumns(606, customized)
assert.equal(columnKeys.reduce((sum, key) => sum + narrower[key], 0), 606)
assert.ok(narrower.name >= columnMinimums.name)
console.log('Task columns fit and resize within the window')
