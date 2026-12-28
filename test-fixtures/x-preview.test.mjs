import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../browser-extension/x-preview.js', import.meta.url), 'utf8')
const context = { URL, location: { href: 'https://x.com/home' }, innerWidth: 1000, innerHeight: 800 }
runInNewContext(source, context)

assert.equal(context.normalizeXUrl('https://x.com/elonmusk/status/2135458009702666748?s=20'), 'https://x.com/elonmusk/status/2135458009702666748')
assert.equal(context.normalizeXUrl('https://twitter.com/i/status/2135458009702666748'), 'https://x.com/i/status/2135458009702666748')
assert.equal(context.normalizeXUrl('https://notx.com/elonmusk/status/2135458009702666748'), null)

const article = href => ({
  querySelector: () => ({ closest: () => ({ href }) }),
  querySelectorAll: () => []
})
const video = (href, paused, width) => ({
  paused,
  ended: false,
  getBoundingClientRect: () => ({ left: 0, top: 0, right: width, bottom: 300 }),
  closest: () => article(href)
})
context.document = { querySelectorAll: () => [
  video('https://x.com/other/status/2135458009702666747', true, 600),
  video('https://x.com/elonmusk/status/2135458009702666748', false, 300)
] }
assert.equal(context.readXCurrentVideo('https://x.com/home'), 'https://x.com/elonmusk/status/2135458009702666748')
context.document = { querySelectorAll: () => [] }
assert.equal(context.readXCurrentVideo('https://x.com/home'), null)
context.location.href = 'https://x.com/elonmusk/status/2135458009702666748?s=20'
assert.equal(context.readXCurrentVideo('https://x.com/elonmusk/status/2135458009702666748?s=20'), 'https://x.com/elonmusk/status/2135458009702666748')
console.log('X post and active feed video detection passed')
