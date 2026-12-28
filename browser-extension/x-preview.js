function normalizeXUrl(source) {
  try {
    const url = new URL(source)
    const host = url.hostname.toLowerCase()
    if (!['x.com', 'twitter.com'].some(root => host === root || host.endsWith(`.${root}`))) return null
    const match = /^\/([\w]{1,15})\/status\/(\d{10,25})\/?$/.exec(url.pathname)
      || /^\/i\/web\/status\/(\d{10,25})\/?$/.exec(url.pathname)
    if (!match) return null
    return `https://x.com/${match.length === 3 ? match[1] : 'i'}/status/${match[match.length - 1]}`
  } catch { return null }
}

function readXCurrentVideo(expectedUrl) {
  const page = new URL(location.href)
  const expected = new URL(expectedUrl)
  if (page.origin !== expected.origin || page.pathname !== expected.pathname) return null
  const canonical = source => {
    try {
      const url = new URL(source, page.origin)
      const host = url.hostname.toLowerCase()
      if (!['x.com', 'twitter.com'].some(root => host === root || host.endsWith(`.${root}`))) return null
      const match = /^\/([\w]{1,15})\/status\/(\d{10,25})\/?$/.exec(url.pathname)
        || /^\/i\/web\/status\/(\d{10,25})\/?$/.exec(url.pathname)
      return match ? `https://x.com/${match.length === 3 ? match[1] : 'i'}/status/${match[match.length - 1]}` : null
    } catch { return null }
  }
  const direct = canonical(page.href)
  if (direct) return direct
  const area = video => {
    const rect = video.getBoundingClientRect()
    return Math.max(0, Math.min(rect.right, innerWidth) - Math.max(rect.left, 0))
      * Math.max(0, Math.min(rect.bottom, innerHeight) - Math.max(rect.top, 0))
  }
  const videos = [...document.querySelectorAll('video')]
    .map(video => ({ video, area: area(video) }))
    .filter(item => item.area >= 19_200 && !item.video.ended)
    .sort((a, b) => Number(a.video.paused) - Number(b.video.paused) || b.area - a.area)
  for (const { video } of videos) {
    const article = video.closest?.('article[data-testid="tweet"]') || video.closest?.('article')
    if (!article) continue
    const timeLink = article.querySelector?.('time')?.closest?.('a[href*="/status/"]')
    const timed = timeLink && canonical(timeLink.href)
    if (timed) return timed
    const links = [...(article.querySelectorAll?.('a[href*="/status/"]') || [])]
      .map(link => canonical(link.href)).filter(Boolean)
    const unique = [...new Set(links)]
    if (unique.length === 1) return unique[0]
  }
  return null
}
