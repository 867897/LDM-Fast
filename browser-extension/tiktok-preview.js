function readTikTokCurrentVideo(expectedUrl) {
  const page = new URL(location.href)
  const expected = new URL(expectedUrl)
  if (page.origin !== expected.origin || page.pathname !== expected.pathname) return null

  const visibleArea = video => {
    const box = video.getBoundingClientRect()
    const width = Math.max(0, Math.min(box.right, innerWidth) - Math.max(box.left, 0))
    const height = Math.max(0, Math.min(box.bottom, innerHeight) - Math.max(box.top, 0))
    return width * height
  }
  const videos = [...document.querySelectorAll('video')]
    .map(video => ({ video, area: visibleArea(video) }))
    .filter(item => item.area >= 20_000 && !item.video.ended)
    .sort((a, b) => Number(a.video.paused) - Number(b.video.paused) || b.area - a.area)
  const active = videos[0]?.video
  if (!active) return null

  const videoPath = /^\/@[\w.-]+\/video\/\d{15,20}\/?$/
  let node = active
  let id = null
  for (let depth = 0; depth < 8 && node; depth++, node = node.parentElement) {
    const match = /^xgwrapper-\d+-(\d{15,20})$/.exec(node.id || '')
    if (match) { id = match[1]; break }
  }
  if (!id) {
    const marked = active.closest?.('[data-e2e="feed-video"]')?.getAttribute('data-player-item-id')
    if (/^\d{15,20}$/.test(marked || '')) id = marked
  }
  node = active
  for (let depth = 0; depth < 12 && node; depth++, node = node.parentElement) {
    const links = [...(node.querySelectorAll?.('a[href*="/video/"]') || [])]
    const direct = links.map(link => {
      try { return new URL(link.href, page.origin) } catch { return null }
    }).filter(link => link?.hostname.endsWith('tiktok.com') && videoPath.test(link.pathname)
      && (!id || link.pathname.endsWith(`/video/${id}`)))
    const unique = [...new Set(direct.map(link => link.pathname.replace(/\/$/, '')))]
    if (depth <= 6 && unique.length === 1) return `https://www.tiktok.com${unique[0]}`
    if (id) {
      const authors = [...(node.querySelectorAll?.('a[data-e2e="video-author-avatar"][href*="/@"]') || [])]
      if (authors.length === 1) {
        let handle = null
        try { handle = /^\/@([\w.-]{1,64})\/?$/.exec(new URL(authors[0].href, page.origin).pathname)?.[1] } catch { /* 无效的作者链接 */ }
        if (handle) return `https://www.tiktok.com/@${handle}/video/${id}`
      }
    }
  }
  return null
}
