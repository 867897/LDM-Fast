import assert from 'node:assert/strict'
import { BLOCK_COUNT, progressBlocks, progressState } from '../src/progress-blocks.js'

const unknown = progressState({ status: 'downloading', downloaded: 50_000_000, total: null })
assert.deepEqual(unknown, { percent: null, unknown: true, indeterminate: true })
const animated = progressBlocks('unknown-job', 0, unknown.indeterminate)
assert.equal((animated.match(/<span /g) || []).length, BLOCK_COUNT)
assert.equal((animated.match(/class="filled"/g) || []).length, 0)

assert.deepEqual(progressState({ status: 'paused', downloaded: 50_000_000, total: null }), {
  percent: null, unknown: true, indeterminate: false
})
assert.equal(progressState({ status: 'completed', downloaded: 50_000_000, total: null }).percent, 100)
assert.equal((progressBlocks('known-job', 37).match(/class="filled"/g) || []).length, 148)
assert.equal((progressBlocks('known-job', 100).match(/class="filled"/g) || []).length, BLOCK_COUNT)
console.log('Known and unknown progress states passed')
