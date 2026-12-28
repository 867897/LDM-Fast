function readBilibiliPageMetadata(expectedUrl) {
  const page = new URL(location.href)
  const expected = new URL(expectedUrl)
  if (page.origin !== expected.origin || page.pathname !== expected.pathname) return null

  let title = document.querySelector('meta[property="og:title"]')?.content
    || document.querySelector('meta[name="twitter:title"]')?.content
    || document.title || ''
  const uploader = document.querySelector('meta[name="author"]')?.content || null
  let duration = null
  const qualities = new Set()
  const bvid = /^\/video\/(BV[\w]+)/i.exec(page.pathname)?.[1]
  const pageBvid = window.__INITIAL_STATE__?.videoData?.bvid
  const playinfo = window.__playinfo__
  if (bvid && pageBvid?.toLowerCase() === bvid.toLowerCase() && playinfo?.code === 0) {
    const info = playinfo.data?.dash ? playinfo.data : playinfo.data?.video_info
    duration = Number(info?.dash?.duration || window.__INITIAL_STATE__?.videoData?.duration) || null
    for (const format of info?.dash?.video || []) {
      const height = Number(format.height)
      if (Number.isInteger(height) && height >= 144 && height <= 4320) qualities.add(height)
    }
  }
  title = title.trim()
  if (!title) return null
  return { title, uploader, duration, qualities: [...qualities].sort((a, b) => b - a).slice(0, 16) }
}
