const BASE = 'http://127.0.0.1:17865'
const tokenInput = document.querySelector('#token')
const urlInput = document.querySelector('#url')
const message = document.querySelector('#message')
const settingsMessage = document.querySelector('#settings-message')
const mainView = document.querySelector('#main-view')
const settingsView = document.querySelector('#settings-view')
const settingsButton = document.querySelector('#open-settings')
const previewBox = document.querySelector('#preview')
const qualityInput = document.querySelector('#quality')
const cookieStatus = document.querySelector('#cookie-status')
function t(key, values = {}) {
  return (chrome.i18n.getMessage(key) || key).replace(/\{([a-zA-Z]+)\}/g, (match, name) => values[name] ?? match)
}
document.documentElement.lang = (chrome.i18n.getMessage('@@ui_locale') || 'en').replace('_', '-')
document.title = t('popupTitle')
if (!document.documentElement.lang.startsWith('zh')) {
  document.querySelector('#website').href = 'https://ldmfast.com/en/#download'
}
for (const element of document.querySelectorAll('[data-i18n]')) element.textContent = t(element.dataset.i18n)
for (const element of document.querySelectorAll('[data-i18n-placeholder]')) element.placeholder = t(element.dataset.i18nPlaceholder)
for (const element of document.querySelectorAll('[data-i18n-title]')) element.title = t(element.dataset.i18nTitle)
for (const element of document.querySelectorAll('[data-i18n-aria-label]')) element.setAttribute('aria-label', t(element.dataset.i18nAriaLabel))
document.querySelector('#extension-version').textContent = `v${chrome.runtime.getManifest().version}`
let activeTab = null
let preview = null
let previewUrl = ''
let cookieRequest = null
let cookieRequestUrl = ''

function status(text, error = false) {
  message.textContent = text
  message.className = error ? 'error' : ''
}

function showSettings(open) {
  mainView.hidden = open
  settingsView.hidden = !open
  settingsButton.hidden = open
  if (open) tokenInput.focus()
  else settingsButton.focus()
}

settingsButton.addEventListener('click', () => showSettings(true))
document.querySelector('#back-to-main').addEventListener('click', () => showSettings(false))

function site(url) {
  try {
    const host = new URL(url).hostname.toLowerCase()
    const matches = root => host === root || host.endsWith(`.${root}`)
    if (matches('youtube.com') || matches('youtu.be')) return { name: 'YouTube', root: 'youtube.com', cookieUrl: 'https://www.youtube.com/' }
    if (matches('bilibili.com') || matches('b23.tv')) return { name: 'Bilibili', root: 'bilibili.com', cookieUrl: 'https://www.bilibili.com/' }
    if (matches('douyin.com')) return { name: t('douyinSite'), root: 'douyin.com', cookieUrl: 'https://www.douyin.com/' }
    if (matches('tiktok.com')) return { name: 'TikTok', root: 'tiktok.com', cookieUrl: 'https://www.tiktok.com/' }
    if (matches('x.com') || matches('twitter.com')) return { name: 'X', root: 'x.com', cookieUrl: 'https://x.com/', cookieUrls: ['https://x.com/', 'https://twitter.com/'], domains: ['x.com', 'twitter.com'] }
  } catch { /* 非网页链接 */ }
  return null
}

async function cookiesForPage(url) {
  const target = site(url)
  if (!target) return []
  if (!activeTab || site(activeTab.url)?.root !== target.root) {
    throw new Error(t('openMatchingVideoSite'))
  }
  const manifest = chrome.runtime.getManifest()
  if (!chrome.cookies?.getAll) {
    throw new Error(t('noCookiePermission', { version: manifest.version }))
  }
  let options = {}
  if (typeof chrome.cookies.getAllCookieStores === 'function') {
    const stores = await chrome.cookies.getAllCookieStores()
    const store = stores.find(item => item.tabIds.includes(activeTab.id))
    if (!store) throw new Error(t('noCookieStore'))
    options = { storeId: store.id }
  }
  const cookieUrls = [...new Set([...(target.cookieUrls || [target.cookieUrl]), new URL(activeTab.url).origin + '/'])]
  const groups = await Promise.all(cookieUrls.map(cookieUrl => chrome.cookies.getAll({ url: cookieUrl, ...options })))
  const unique = new Map()
  for (const cookie of groups.flat()) {
    const domain = cookie.domain.replace(/^\./, '').toLowerCase()
    if (!(target.domains || [target.root]).some(root => domain === root || domain.endsWith(`.${root}`))) continue
    const key = `${cookie.domain}\t${cookie.path}\t${cookie.name}`
    unique.set(key, {
      domain: cookie.domain,
      path: cookie.path,
      name: cookie.name,
      value: cookie.value,
      secure: cookie.secure,
      hostOnly: cookie.hostOnly,
      httpOnly: cookie.httpOnly,
      expirationDate: cookie.expirationDate ?? null
    })
  }
  return [...unique.values()]
}

function getPageCookies(url) {
  if (cookieRequestUrl === url && cookieRequest) return cookieRequest
  cookieRequestUrl = url
  cookieRequest = cookiesForPage(url).catch(error => {
    if (cookieRequestUrl === url) { cookieRequest = null; cookieRequestUrl = '' }
    throw error
  })
  return cookieRequest
}

async function send(type, payload) {
  const token = (await chrome.storage.local.get('token')).token
  if (!token) throw new Error(t('missingPairingCode'))
  let response
  try {
    response = await fetch(`${BASE}/${type}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-LSR-Token': token },
      body: JSON.stringify(payload)
    })
  } catch {
    throw new Error(t('appUnavailable'))
  }
  const data = await response.json()
  if (!response.ok) throw new Error(data.error || t('requestFailed', { status: response.status }))
  return data
}

function renderPreview(data) {
  preview = data
  previewUrl = urlInput.value.trim()
  previewBox.hidden = !data?.video
  if (!data?.video) return
  document.querySelector('#video-title').textContent = data.video.title
  const duration = data.video.duration ? ` · ${t('minutesSeconds', { minutes: Math.floor(data.video.duration / 60), seconds: data.video.duration % 60 })}` : ''
  document.querySelector('#video-meta').textContent = `${data.video.site}${data.video.uploader ? ` · ${data.video.uploader}` : ''}${duration}`
  qualityInput.replaceChildren(new Option(t(data.pending ? 'qualityLoading' : 'bestQuality'), ''))
  qualityInput.disabled = !!data.pending
  for (const height of data.video.qualities || []) qualityInput.add(new Option(`${height}p`, String(height)))
}

async function pagePreview(url) {
  if (url !== activeTab?.url || !activeTab?.id || !chrome.scripting?.executeScript) return null
  const reader = site(url)?.root === 'youtube.com' ? readYouTubePageMetadata
    : site(url)?.root === 'bilibili.com' ? readBilibiliPageMetadata : null
  if (!reader) return null
  try {
    const result = await chrome.scripting.executeScript({
      target: { tabId: activeTab.id },
      world: 'MAIN',
      func: reader,
      args: [url]
    })
    return result?.[0]?.result || null
  } catch { return null }
}

async function videoUrl(url) {
  if (site(url)?.root === 'x.com') {
    const normalized = normalizeXUrl(url)
    if (normalized) { urlInput.value = normalized; return normalized }
    if (url !== activeTab?.url || !activeTab?.id || !chrome.scripting?.executeScript) {
      throw new Error(t('xOpenCurrent'))
    }
    let result
    try {
      const response = await chrome.scripting.executeScript({ target: { tabId: activeTab.id }, world: 'MAIN', func: readXCurrentVideo, args: [url] })
      result = response?.[0]?.result
    } catch { /* 页面结构或扩展注入限制 */ }
    if (!result) throw new Error(t('xNoPost'))
    urlInput.value = result
    return result
  }
  if (site(url)?.root === 'douyin.com') {
    const normalized = normalizeDouyinUrl(url)
    if (normalized) { urlInput.value = normalized; return normalized }
    if (url !== activeTab?.url || !activeTab?.id || !chrome.scripting?.executeScript) {
      throw new Error(t('douyinOpenCurrent'))
    }
    let result
    try {
      const response = await chrome.scripting.executeScript({
        target: { tabId: activeTab.id },
        world: 'MAIN',
        func: readDouyinCurrentVideo,
        args: [url]
      })
      result = response?.[0]?.result
    } catch { /* 页面结构或扩展注入限制 */ }
    if (!result) throw new Error(t('douyinNoVideo'))
    urlInput.value = result
    return result
  }
  if (site(url)?.root !== 'tiktok.com' || /^\/@[\w.-]+\/video\/\d{15,20}\/?$/.test(new URL(url).pathname)) return url
  if (url !== activeTab?.url || !activeTab?.id || !chrome.scripting?.executeScript) {
    throw new Error(t('tiktokOpenCurrent'))
  }
  let result
  try {
    const response = await chrome.scripting.executeScript({
      target: { tabId: activeTab.id },
      world: 'MAIN',
      func: readTikTokCurrentVideo,
      args: [url]
    })
    result = response?.[0]?.result
  } catch { /* 页面结构或扩展注入限制 */ }
  if (!result) throw new Error(t('tiktokNoVideo'))
  urlInput.value = result
  return result
}

async function recognize() {
  const url = await videoUrl(urlInput.value.trim())
  const current = site(url)
  if (!current) throw new Error(t('unsupportedPage'))
  status(t('readingQuality'))
  cookieStatus.textContent = ''
  const cookiesPromise = getPageCookies(url)
  let quick = await pagePreview(url)
  if (quick) {
    renderPreview({ pending: !quick.qualities.length, video: { ...quick, site: current.name } })
    status(quick.qualities.length ? t('readPlayerQualities', { count: quick.qualities.length }) : t('titleChecking', { title: quick.title }))
  }
  if (!quick?.qualities.length && current.root === 'youtube.com') {
    const htmlQuick = await youtubeHtmlPreview(url)
    if (htmlQuick) {
      quick = htmlQuick
      renderPreview({ video: { ...quick, site: current.name } })
      status(t('readYoutubeQualities', { count: quick.qualities.length }))
    }
  }
  const cookies = await cookiesPromise
  cookieStatus.textContent = t('cookieCount', { site: current.name, count: cookies.length })
  if (quick?.qualities.length) return
  status(t('fallbackParsing'))
  const data = await send('preview', { url, cookies })
  if (urlInput.value.trim() === url) {
    renderPreview(data)
    status(t('gotQuality', { title: data.video?.title || t('video') }))
  }
}

chrome.storage.local.get('token').then(({ token }) => { tokenInput.value = token || '' })
chrome.tabs.query({ active: true, currentWindow: true }).then(tabs => {
  activeTab = tabs[0] || null
  if (/^https?:\/\//i.test(activeTab?.url || '')) urlInput.value = activeTab.url
  const current = site(urlInput.value)
  cookieStatus.textContent = current ? t('detectedSite', { site: current.name }) : t('unsupportedSite')
})

urlInput.addEventListener('input', () => { preview = null; previewUrl = ''; cookieRequest = null; cookieRequestUrl = ''; previewBox.hidden = true })

document.querySelector('#save-token').addEventListener('click', async () => {
  const token = tokenInput.value.trim()
  if (!/^[0-9a-f-]{36}$/i.test(token)) { settingsMessage.textContent = t('invalidPairingCode'); settingsMessage.className = 'error'; return }
  await chrome.storage.local.set({ token })
  settingsMessage.textContent = t('pairingSaved')
  settingsMessage.className = ''
})

document.querySelector('#detect').addEventListener('click', async () => {
  const button = document.querySelector('#detect')
  button.disabled = true
  try { await recognize() } catch (error) { status(String(error.message || error), true) }
  finally { button.disabled = false }
})

document.querySelector('#send').addEventListener('click', async () => {
  const button = document.querySelector('#send')
  if (!/^https?:\/\//i.test(urlInput.value.trim())) { status(t('invalidUrl'), true); return }
  button.disabled = true
  const originalText = button.textContent
  button.textContent = t('sending')
  try {
    const url = await videoUrl(urlInput.value.trim())
    const current = site(url)
    status(t(current ? 'readingCookiesSending' : 'sendingTask'))
    const cookies = current ? await getPageCookies(url) : []
    const data = await send('add', {
      url,
      kind: current ? 'video' : 'auto',
      filename: current && previewUrl === url ? (preview?.filename || preview?.video?.title) : null,
      videoQuality: current && previewUrl === url && qualityInput.value ? Number(qualityInput.value) : null,
      cookies
    })
    status(t('added', { filename: data.filename }))
  } catch (error) { status(String(error.message || error), true) }
  finally { button.textContent = originalText; button.disabled = false }
})

