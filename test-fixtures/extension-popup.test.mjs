import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import test from 'node:test'

const root = path.resolve('browser-extension')
const manifest = JSON.parse(fs.readFileSync(path.join(root, 'manifest.json'), 'utf8'))
const locales = Object.fromEntries(['en', 'zh_CN', 'zh_TW'].map(locale => [
  locale, JSON.parse(fs.readFileSync(path.join(root, '_locales', locale, 'messages.json'), 'utf8'))
]))

test('extension package has complete locales and icon files', () => {
  const keys = Object.keys(locales.en).sort()
  for (const locale of Object.values(locales)) assert.deepEqual(Object.keys(locale).sort(), keys)
  for (const size of [16, 32, 48, 128]) {
    assert.ok(fs.statSync(path.join(root, manifest.icons[size])).size > 100)
  }
  const used = [...fs.readFileSync(path.join(root, 'popup.js'), 'utf8').matchAll(/\bt\('([a-zA-Z]+)'/g)].map(match => match[1])
  for (const key of used) assert.ok(locales.en[key], `missing locale key: ${key}`)
})

test('store package does not offer cookie copying', () => {
  const popupHtml = fs.readFileSync(path.join(root, 'popup.html'), 'utf8')
  const popupJs = fs.readFileSync(path.join(root, 'popup.js'), 'utf8')
  assert.ok(manifest.permissions.includes('cookies'))
  assert.ok(!manifest.permissions.includes('clipboardWrite'))
  assert.doesNotMatch(popupHtml, /copy-cookies|copyAccountCookies/)
  assert.doesNotMatch(popupJs, /navigator\.clipboard|netscapeCookies|accountCookies|copy-cookies/)
  assert.match(popupJs, /const cookiesPromise = getPageCookies\(url\)/)
})
