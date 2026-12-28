const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')

const source = fs.readFileSync('browser-extension/douyin-preview.js', 'utf8')
const context = { URL }
vm.runInNewContext(source, context)

assert.equal(
  context.normalizeDouyinUrl('https://www.douyin.com/jingxuan?modal_id=7711978010534538427'),
  'https://www.douyin.com/video/7711978010534538427'
)
assert.equal(context.normalizeDouyinUrl('https://www.douyin.com/jingxuan'), null)
assert.equal(
  context.normalizeDouyinUrl('https://www.douyin.com/user/self?from_tab_name=main&modal_id=7720200935498603706&showSubTab=video&showTab=record'),
  'https://www.douyin.com/video/7720200935498603706'
)
assert.equal(context.normalizeDouyinUrl('https://www.douyin.com/user/self'), null)
assert.equal(
  context.normalizeDouyinUrl('https://www.douyin.com/video/7711978010534538427'),
  'https://www.douyin.com/video/7711978010534538427'
)
const card = { classList: ['sliderVideo', 'video_7722113074078200169'], parentElement: null }
const playing = {
  ended: false, paused: false, parentElement: card,
  getBoundingClientRect: () => ({ left: 100, top: 50, right: 900, bottom: 750 })
}
const preload = {
  ended: false, paused: true, parentElement: { classList: [], parentElement: null },
  getBoundingClientRect: () => ({ left: 0, top: 800, right: 1200, bottom: 800 })
}
context.location = { href: '' }
context.document = {
  documentElement: { clientWidth: 1200, clientHeight: 800 },
  querySelectorAll: () => [preload, playing]
}
for (const page of ['https://www.douyin.com/?recommend=1', 'https://www.douyin.com/follow', 'https://www.douyin.com/friend']) {
  context.location.href = page
  assert.equal(context.readDouyinCurrentVideo(page), 'https://www.douyin.com/video/7722113074078200169')
}
assert.equal(context.readDouyinCurrentVideo('https://www.douyin.com/other'), null)
context.document.querySelectorAll = () => [preload]
assert.equal(context.readDouyinCurrentVideo(context.location.href), null)
console.log('Douyin page and current video tests passed')
