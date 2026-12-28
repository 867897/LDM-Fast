import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import packageJson from '../package.json'

const macOS = navigator.platform.toLowerCase().includes('mac')

export function startUpdater(showToast) {
  const status = document.querySelector('#update-status')
  const backdrop = document.querySelector('#update-backdrop')
  const description = document.querySelector('#update-description')
  const progressWrap = document.querySelector('#update-progress-wrap')
  const progress = document.querySelector('#update-progress')
  const progressLabel = document.querySelector('#update-progress-label')
  const cancel = document.querySelector('#update-cancel')
  const confirm = document.querySelector('#update-confirm')
  const foreign = document.querySelector('#update-foreign')
  let available = null
  let busy = false

  async function check() {
    try {
      available = await invoke('check_update')
      status.textContent = available ? `发现更新 v${available.version} · ${available.installable ? (macOS ? '点击下载' : '点击安装') : '安装包待发布'}` : `LDM Fast v${packageJson.version}`
      status.classList.toggle('available', !!available)
      status.title = ''
    } catch (error) {
      available = null
      status.textContent = '检查更新失败 · 点击重试'
      status.classList.add('available')
      status.title = String(error)
    }
  }
  function close() {
    if (busy) return
    backdrop.classList.remove('open')
    backdrop.setAttribute('aria-hidden', 'true')
  }
  status.addEventListener('click', async () => {
    if (!available) { await check(); if (!available) { showToast('当前没有可用更新'); return } }
    description.textContent = `可更新至 v${available.version}${available.installable ? (macOS ? '（下载安装新的 DMG）' : `（${(available.size / 1024 / 1024).toFixed(1)} MB）`) : '（安装包待发布）'}${available.notes ? `。${available.notes}` : ''}`
    confirm.textContent = macOS ? '国内下载' : '立即更新'
    confirm.hidden = macOS ? !available.downloadUrl : !available.installable
    foreign.hidden = !macOS || !available.foreignDownloadUrl
    progressWrap.hidden = true
    progress.value = 0
    progressLabel.textContent = '准备中…'
    backdrop.classList.add('open')
    backdrop.setAttribute('aria-hidden', 'false')
    if (!confirm.hidden) confirm.focus()
    else if (!foreign.hidden) foreign.focus()
    else cancel.focus()
  })
  cancel.addEventListener('click', close)
  backdrop.addEventListener('click', e => { if (e.target === backdrop) close() })
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && backdrop.classList.contains('open')) close() })
  async function openMacDownload(source) {
    if (busy) return
    busy = true
    confirm.disabled = true
    foreign.disabled = true
    try {
      await invoke('install_update', { expectedVersion: available.version, source })
      busy = false
      close()
      showToast('已在浏览器打开 Mac 下载地址')
    } catch (error) {
      busy = false
      showToast(String(error), true)
    } finally {
      confirm.disabled = false
      foreign.disabled = false
    }
  }
  foreign.addEventListener('click', () => openMacDownload('foreign'))
  confirm.addEventListener('click', async () => {
    if (busy) return
    if (macOS) { await openMacDownload('domestic'); return }
    busy = true
    confirm.disabled = true
    cancel.disabled = true
    progressWrap.hidden = false
    progressLabel.textContent = '正在准备更新…'
    try { await invoke('install_update', { expectedVersion: available.version }) }
    catch (error) {
      busy = false
      confirm.disabled = false
      cancel.disabled = false
      progressLabel.textContent = String(error)
      showToast(String(error), true)
    }
  })
  listen('update-progress', ({ payload }) => {
    progress.value = payload.percent
    progressLabel.textContent = payload.message
    if (payload.error) {
      busy = false
      confirm.disabled = false
      cancel.disabled = false
      showToast(payload.message, true)
    }
  }).catch(error => showToast(`无法监听更新进度：${error}`, true))
  check()
  setInterval(check, 60_000)
  document.addEventListener('update-settings-changed', check)
}
