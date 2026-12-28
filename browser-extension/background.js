const BASE = 'http://127.0.0.1:17865'
const t = key => chrome.i18n.getMessage(key) || key

function videoSite(url) {
  try {
    const host = new URL(url).hostname.toLowerCase()
    return ['youtube.com', 'youtu.be', 'bilibili.com', 'b23.tv', 'douyin.com', 'tiktok.com', 'x.com', 'twitter.com']
      .some(root => host === root || host.endsWith(`.${root}`))
  } catch { return false }
}

async function request(path, payload) {
  const { token } = await chrome.storage.local.get('token')
  if (!token) throw new Error(t('missingPairingCode'))
  let response
  try {
    response = await fetch(`${BASE}/${path}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-LSR-Token': token },
      body: JSON.stringify(payload)
    })
  } catch {
    throw new Error(t('appUnavailable'))
  }
  const data = await response.json()
  if (!response.ok) throw new Error(data.error || t('requestFailed').replace('{status}', response.status))
  return data
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({ id: 'ldm-add-link', title: t('contextMenu'), contexts: ['link'] })
})

chrome.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  const url = changeInfo.url || tab.url || ''
  if (changeInfo.status === 'complete' || changeInfo.url) {
    chrome.action.setBadgeText({ tabId, text: videoSite(url) ? t('videoBadge') : '' })
    if (videoSite(url)) chrome.action.setBadgeBackgroundColor({ tabId, color: '#267ed4' })
  }
})

chrome.contextMenus.onClicked.addListener(async info => {
  if (info.menuItemId !== 'ldm-add-link' || !info.linkUrl) return
  try {
    await request('add', { url: info.linkUrl })
    await chrome.action.setBadgeBackgroundColor({ color: '#21a982' })
    await chrome.action.setBadgeText({ text: '✓' })
  } catch (error) {
    await chrome.action.setBadgeBackgroundColor({ color: '#cb664e' })
    await chrome.action.setBadgeText({ text: '!' })
  }
  setTimeout(() => chrome.action.setBadgeText({ text: '' }), 4000)
})

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!['add', 'preview'].includes(message?.type)) return
  request(message.type, message.payload || {}).then(
    data => sendResponse({ ok: true, data }),
    error => sendResponse({ ok: false, error: String(error.message || error) })
  )
  return true
})
