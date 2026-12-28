function normalizeDouyinUrl(url) {
  const parsed = new URL(url)
  const id = parsed.searchParams.get('modal_id')
  if (id !== null) return /^\d{15,20}$/.test(id) ? `https://www.douyin.com/video/${id}` : null
  if (/^\/video\/\d{15,20}\/?$/.test(parsed.pathname) || parsed.hostname === 'v.douyin.com') return url
  return null
}

function readDouyinCurrentVideo(url) {
  if (location.href !== url) return null
  const width = document.documentElement.clientWidth
  const height = document.documentElement.clientHeight
  let best = null
  for (const video of document.querySelectorAll('video')) {
    if (video.ended) continue
    const rect = video.getBoundingClientRect()
    const visibleWidth = Math.max(0, Math.min(rect.right, width) - Math.max(rect.left, 0))
    const visibleHeight = Math.max(0, Math.min(rect.bottom, height) - Math.max(rect.top, 0))
    const area = visibleWidth * visibleHeight
    if (area < 19200) continue
    let id = null
    for (let node = video, depth = 0; node && depth < 12; node = node.parentElement, depth++) {
      for (const name of node.classList || []) {
        const match = /^video_(\d{15,20})$/.exec(name)
        if (match) { id = match[1]; break }
      }
      if (id) break
    }
    if (!id) continue
    const score = (video.paused ? 0 : 1e9) + area
    if (!best || score > best.score) best = { id, score }
  }
  return best ? `https://www.douyin.com/video/${best.id}` : null
}
