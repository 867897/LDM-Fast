const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')

const source = fs.readFileSync('browser-extension/tiktok-preview.js', 'utf8')
const home = 'https://www.tiktok.com/'
const author = { href: 'https://www.tiktok.com/@barbaradontsiou' }
const card = { parentElement: null, querySelectorAll: selector => selector.includes('video-author-avatar') ? [author] : [] }
const wrapper = { id: 'xgwrapper-0-7612345678901234567', parentElement: card, querySelectorAll: () => [] }
const playing = {
  paused: false, ended: false, parentElement: wrapper,
  getBoundingClientRect: () => ({ left: 100, top: 100, right: 800, bottom: 800 }),
  closest: () => ({ getAttribute: () => '7612345678901234567' }),
  querySelectorAll: () => []
}
const preloaded = {
  paused: true, ended: false, parentElement: null,
  getBoundingClientRect: () => ({ left: 100, top: 100, right: 800, bottom: 800 }),
  querySelectorAll: () => []
}
const context = {
  URL, innerWidth: 1000, innerHeight: 1000, location: { href: home },
  document: { querySelectorAll: () => [preloaded, playing] }
}
vm.runInNewContext(source, context)
assert.equal(context.readTikTokCurrentVideo(home), 'https://www.tiktok.com/@barbaradontsiou/video/7612345678901234567')
assert.equal(context.readTikTokCurrentVideo('https://www.tiktok.com/foryou'), null)
wrapper.id = ''
assert.equal(context.readTikTokCurrentVideo(home), 'https://www.tiktok.com/@barbaradontsiou/video/7612345678901234567')
playing.closest = () => null
assert.equal(context.readTikTokCurrentVideo(home), null)
console.log('TikTok current video tests passed')
