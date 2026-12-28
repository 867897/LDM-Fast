export const BLOCK_COUNT = 400

export function progressState(job) {
  if (job.status === 'completed') return { percent: 100, unknown: false, indeterminate: false }
  const total = Number(job.total)
  if (job.total != null && Number.isFinite(total) && total > 0) {
    return { percent: Math.min(99, Math.round(job.downloaded / total * 100)), unknown: false, indeterminate: false }
  }
  return { percent: null, unknown: true, indeterminate: job.status === 'downloading' }
}

export function progressBlocks(id, percent, indeterminate = false) {
  let seed = 2166136261
  for (const char of id) seed = Math.imul(seed ^ char.charCodeAt(0), 16777619) >>> 0

  if (indeterminate) {
    return Array.from({ length: BLOCK_COUNT }, () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
      return `<span style="--pulse-delay:-${seed % 2800}ms"></span>`
    }).join('')
  }

  const order = Array.from({ length: BLOCK_COUNT }, (_, index) => index)
  for (let index = BLOCK_COUNT - 1; index > 0; index--) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    const swap = seed % (index + 1)
    ;[order[index], order[swap]] = [order[swap], order[index]]
  }
  const filledCount = Math.max(0, Math.min(BLOCK_COUNT, Math.round(percent * BLOCK_COUNT / 100)))
  const filled = new Set(order.slice(0, filledCount))
  return order.map((_, index) => `<span class="${filled.has(index) ? 'filled' : ''}"></span>`).join('')
}
