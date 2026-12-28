export const columnKeys = ['name', 'size', 'status', 'progress', 'speed', 'detail']
export const columnMinimums = { name: 180, size: 55, status: 58, progress: 70, speed: 68, detail: 44 }
export const defaultColumnWeights = { name: 436, size: 76, status: 72, progress: 90, speed: 82, detail: 52 }

export function fitColumns(space, weights = defaultColumnWeights) {
  const minimumTotal = columnKeys.reduce((sum, key) => sum + columnMinimums[key], 0)
  let remainingSpace = Math.max(minimumTotal, Math.floor(space))
  let remaining = [...columnKeys]
  const result = {}
  const weight = key => Number.isFinite(weights[key]) && weights[key] > 0 ? weights[key] : defaultColumnWeights[key]

  while (remaining.length) {
    const totalWeight = remaining.reduce((sum, key) => sum + weight(key), 0)
    const belowMinimum = remaining.filter(key => remainingSpace * weight(key) / totalWeight < columnMinimums[key])
    if (!belowMinimum.length) break
    for (const key of belowMinimum) {
      result[key] = columnMinimums[key]
      remainingSpace -= columnMinimums[key]
    }
    remaining = remaining.filter(key => !belowMinimum.includes(key))
  }

  if (remaining.length) {
    const totalWeight = remaining.reduce((sum, key) => sum + weight(key), 0)
    const fractions = remaining.map(key => ({ key, exact: remainingSpace * weight(key) / totalWeight }))
    for (const { key, exact } of fractions) result[key] = Math.floor(exact)
    let leftover = remainingSpace - remaining.reduce((sum, key) => sum + result[key], 0)
    fractions.sort((a, b) => (b.exact % 1) - (a.exact % 1))
    for (const { key } of fractions) {
      if (!leftover) break
      result[key]++
      leftover--
    }
  }
  return result
}

export function resizeAdjacentColumns(widths, key, delta) {
  const index = columnKeys.indexOf(key)
  if (index < 0 || index === columnKeys.length - 1) return { ...widths }
  const next = columnKeys[index + 1]
  const applied = Math.max(
    columnMinimums[key] - widths[key],
    Math.min(widths[next] - columnMinimums[next], Math.round(delta))
  )
  return { ...widths, [key]: widths[key] + applied, [next]: widths[next] - applied }
}
