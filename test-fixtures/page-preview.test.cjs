const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')

const youtubeSource = fs.readFileSync('browser-extension/youtube-preview.js', 'utf8')
const bilibiliSource = fs.readFileSync('browser-extension/bilibili-preview.js', 'utf8')
function inspect(url, window, movie) {
  const context = {
    URL,
    location: { href: url },
    window,
    document: { title: '网页标题', querySelector: () => null, getElementById: () => movie || null }
  }
  const youtube = new URL(url).hostname.endsWith('youtube.com')
  vm.runInNewContext(youtube ? youtubeSource : bilibiliSource, context)
  return youtube ? context.readYouTubePageMetadata(url) : context.readBilibiliPageMetadata(url)
}

const youtube = 'https://www.youtube.com/watch?v=abc'
const player = {
  playabilityStatus: { status: 'OK' },
  videoDetails: { videoId: 'abc', title: '视频标题', author: '作者', lengthSeconds: '120' },
  streamingData: { formats: [{ height: 360 }], adaptiveFormats: [{ height: 1080 }, { height: 720 }, { height: 1080 }] }
}
assert.deepEqual(Array.from(inspect(youtube, { ytInitialPlayerResponse: player }).qualities), [1080, 720, 360])
assert.equal(inspect(youtube, { ytInitialPlayerResponse: { ...player, videoDetails: { videoId: 'other' } } }).qualities.length, 0)
assert.deepEqual(Array.from(inspect(youtube, {}, { getPlayerResponse: () => player }).qualities), [1080, 720, 360])
assert.deepEqual(Array.from(inspect(youtube, {}, {
  getVideoData: () => ({ video_id: 'abc' }), getAvailableQualityLevels: () => ['hd1080', 'hd720', 'large']
}).qualities), [1080, 720, 480])
const htmlContext = { URL }
vm.runInNewContext(youtubeSource, htmlContext)
const parsed = htmlContext.parseYouTubeHtml(`var ytInitialPlayerResponse = ${JSON.stringify({
  ...player, videoDetails: { ...player.videoDetails, title: 'Curly }; in title' }
})};`, youtube)
assert.deepEqual(Array.from(parsed.qualities), [1080, 720, 360])

const bilibili = 'https://www.bilibili.com/video/BV123abc'
const page = {
  __INITIAL_STATE__: { videoData: { bvid: 'BV123abc' } },
  __playinfo__: { code: 0, data: { dash: { video: [{ height: 1080 }, { height: 480 }] } } }
}
assert.deepEqual(Array.from(inspect(bilibili, page).qualities), [1080, 480])
assert.equal(inspect(bilibili, { ...page, __INITIAL_STATE__: { videoData: { bvid: 'BVother' } } }).qualities.length, 0)
console.log('page preview: YouTube and Bilibili quality tests passed')
