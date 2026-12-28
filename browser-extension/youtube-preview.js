function readYouTubePageMetadata(expectedUrl) {
  const page = new URL(location.href)
  const expected = new URL(expectedUrl)
  if (page.origin !== expected.origin || page.pathname !== expected.pathname) return null
  const videoId = page.searchParams.get('v')
  if (!videoId || videoId !== expected.searchParams.get('v')) return null

  let title = document.querySelector('meta[property="og:title"]')?.content
    || document.querySelector('meta[name="twitter:title"]')?.content
    || document.title || ''
  let uploader = document.querySelector('meta[name="author"]')?.content || null
  let duration = null
  const qualities = new Set()
  const movie = document.getElementById('movie_player')
  const players = []
  if (typeof movie?.getPlayerResponse === 'function') {
    try { players.push(movie.getPlayerResponse()) } catch { /* fallback */ }
  }
  players.push(window.ytInitialPlayerResponse)
  if (window.ytplayer?.config?.args?.player_response) {
    try { players.push(JSON.parse(window.ytplayer.config.args.player_response)) } catch { /* fallback */ }
  }
  for (const player of players) {
    if (player?.videoDetails?.videoId !== videoId || player?.playabilityStatus?.status !== 'OK') continue
    title = player.videoDetails.title || title
    uploader = player.videoDetails.author || uploader
    duration = Number(player.videoDetails.lengthSeconds) || null
    for (const format of [...(player.streamingData?.formats || []), ...(player.streamingData?.adaptiveFormats || [])]) {
      const height = Number(format.height || /^(\d+)p/.exec(format.qualityLabel || '')?.[1])
      if (Number.isInteger(height) && height >= 144 && height <= 4320) qualities.add(height)
    }
    if (qualities.size) break
  }
  if (!qualities.size && typeof movie?.getAvailableQualityLevels === 'function') {
    try {
      if (movie.getVideoData?.()?.video_id === videoId) {
        const levels = { tiny: 144, small: 240, medium: 360, large: 480 }
        for (const level of movie.getAvailableQualityLevels() || []) {
          const height = levels[level] || Number(/^hd(\d+)$/.exec(level)?.[1])
          if (Number.isInteger(height) && height >= 144 && height <= 4320) qualities.add(height)
        }
      }
    } catch { /* fallback */ }
  }
  title = title.trim()
  if (!title) return null
  return { title, uploader, duration, qualities: [...qualities].sort((a, b) => b - a).slice(0, 16) }
}

function parseYouTubeHtml(html, url) {
  const marker = /\bytInitialPlayerResponse\s*=\s*\{/.exec(html)
  if (!marker) return null
  const start = html.indexOf('{', marker.index)
  let depth = 0
  let quoted = false
  let escaped = false
  let end = -1
  for (let i = start; i < html.length && i < start + 4_000_000; i++) {
    const ch = html[i]
    if (quoted) {
      if (escaped) escaped = false
      else if (ch === '\\') escaped = true
      else if (ch === '"') quoted = false
    } else if (ch === '"') quoted = true
    else if (ch === '{') depth++
    else if (ch === '}' && --depth === 0) { end = i + 1; break }
  }
  if (end < 0) return null
  let player
  try { player = JSON.parse(html.slice(start, end)) } catch { return null }
  const videoId = new URL(url).searchParams.get('v')
  if (!videoId || player?.videoDetails?.videoId !== videoId || player?.playabilityStatus?.status !== 'OK') return null
  const qualities = new Set()
  for (const format of [...(player.streamingData?.formats || []), ...(player.streamingData?.adaptiveFormats || [])]) {
    const height = Number(format.height || /^(\d+)p/.exec(format.qualityLabel || '')?.[1])
    if (Number.isInteger(height) && height >= 144 && height <= 4320) qualities.add(height)
  }
  if (!qualities.size) return null
  return {
    title: player.videoDetails.title || chrome.i18n.getMessage('video'),
    uploader: player.videoDetails.author || null,
    duration: Number(player.videoDetails.lengthSeconds) || null,
    qualities: [...qualities].sort((a, b) => b - a).slice(0, 16)
  }
}

async function youtubeHtmlPreview(url) {
  if (!new URL(url).hostname.endsWith('youtube.com')) return null
  try {
    const response = await fetch(url, { credentials: 'include', cache: 'force-cache', signal: AbortSignal.timeout(5000) })
    if (!response.ok) return null
    const html = await response.text()
    return html.length <= 4_000_000 ? parseYouTubeHtml(html, url) : null
  } catch { return null }
}
