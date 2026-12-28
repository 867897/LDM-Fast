import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager'
import { layout } from './layout.js'
import { initLanguage } from './i18n.js'
import { columnKeys, defaultColumnWeights, fitColumns, resizeAdjacentColumns } from './task-columns.js'
import { progressBlocks, progressState } from './progress-blocks.js'
import { startUpdater } from './updater.js'
import { buildTorrentTree, defaultTorrentSelection, isPaddingFile, isVideoFile, singleTorrentRoot } from './torrent-tree.js'
import './style.css'
import './compact.css'

const app = document.querySelector('#app')
let jobs = []
let lastJobsSnapshot = null
let licenseActivated = false
let filter = 'all'
let page = 'tasks'
let selectedJobIds = new Set()
let pendingRemoval = null
let removalBusy = false
let componentStatuses = []
const installingComponents = new Set()
const componentErrors = new Map()
let componentStatusGeneration = 0
let dialogOpen = false
let busy = false
let preview = null
let previewKey = ''
let previewPromise = null
let previewError = ''
let previewTimer = null
let previewGeneration = 0
let manualName = false
let selectedFiles = new Set()
let torrentTree = null
let expandedFolders = new Set()
let clipboardLastText = null
let clipboardLink = null
let clipboardPreview = null
let clipboardGeneration = 0
let clipboardMonitoring = true
let detailJobId = null
let replacingUrl = false
let douyinPreview = null
let douyinGeneration = 0
let douyinBusy = false
let douyinHistory = []
let douyinHistoryGeneration = 0
let activeToolSite = 'douyin'
let fileQuery = ''
let filePage = 0
const FILES_PER_PAGE = 80

const labels = { downloading: '下载中', pausing: '正在暂停', paused: '已暂停', queued: '排队中', completed: '已完成', error: '失败' }
const categoryLabels = { all: '所有下载', active: '正在下载', done: '已完成', video: '视频', document: '文档', music: '音乐', archive: '压缩包', program: '程序', other: '其他' }
const componentNames = { 'rqbit.exe': 'BT / 磁力链', 'yt-dlp.exe': '视频解析', 'ffmpeg.exe': '视频合并' }

function expiredSignedLink(url) {
  try {
    const parsed = new URL(url)
    const expiry = parsed.searchParams.get('se')
    if (!parsed.searchParams.has('sig') || !expiry) return null
    const time = Date.parse(expiry)
    return Number.isFinite(time) && time <= Date.now() ? new Date(time) : null
  } catch { return null }
}

function initialExpandedTorrentFolders(tree) {
  return new Set(tree ? [tree.root.id, ...[...tree.root.folders.values()].slice(0, 3).map(folder => folder.id)] : [])
}

function categoryOf(job) {
  if (job.kind === 'video') return 'video'
  const ext = (job.filename || '').split('.').pop().toLowerCase()
  if (['mp4', 'mkv', 'mov', 'avi', 'webm', 'flv', 'wmv', 'm4v', 'ts'].includes(ext)) return 'video'
  if (['pdf', 'doc', 'docx', 'txt', 'md', 'rtf', 'odt', 'xls', 'xlsx', 'csv', 'ppt', 'pptx', 'epub'].includes(ext)) return 'document'
  if (['mp3', 'flac', 'wav', 'm4a', 'aac', 'ogg', 'wma', 'ape'].includes(ext)) return 'music'
  if (['zip', 'rar', '7z', 'tar', 'gz', 'bz2', 'xz', 'zst', 'iso'].includes(ext)) return 'archive'
  if (['exe', 'msi', 'msix', 'apk', 'deb', 'rpm', 'dmg', 'pkg', 'appx'].includes(ext)) return 'program'
  return 'other'
}

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
}

function formatBytes(n) {
  if (n == null) return '未知'
  if (n < 1024) return `${n} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let i = -1
  do { n /= 1024; i++ } while (n >= 1024 && i < units.length - 1)
  return `${n.toFixed(n < 10 ? 1 : 0)} ${units[i]}`
}

function formatTime(milliseconds) {
  if (!milliseconds) return '未记录'
  const date = new Date(milliseconds)
  return Number.isNaN(date.getTime()) ? '未记录' : date.toLocaleString('zh-CN', { hour12: false })
}

function showToast(message, error = false) {
  const el = document.querySelector('#toast')
  el.textContent = message
  el.className = `toast visible ${error ? 'error' : ''}`
  clearTimeout(showToast.timer)
  showToast.timer = setTimeout(() => el.classList.remove('visible'), 4500)
}

function downloadLinkFromClipboard(value) {
  const text = String(value ?? '').trim()
  if (!text || text.length > 4096 || /[\r\n]/.test(text)) return null
  if (/^(?:[a-zA-Z]:[\\/]|\/).+\.torrent$/i.test(text)) return text
  try {
    const url = new URL(text)
    if (url.protocol === 'magnet:' && /^urn:btih:|^urn:btmh:/i.test(url.searchParams.get('xt') || '')) return text
    if (url.protocol === 'http:' || url.protocol === 'https:') return text
  } catch { /* 剪贴板可能是普通文字。 */ }
  return null
}

function renderClipboardBanner() {
  const banner = document.querySelector('#clipboard-banner')
  if (!clipboardMonitoring || !clipboardLink || dialogOpen) { banner.classList.remove('visible'); banner.innerHTML = ''; return }
  banner.innerHTML = `<div><strong>检测到下载链接</strong><span title="${escapeHtml(clipboardLink)}">${escapeHtml(clipboardLink)}</span></div><button type="button" class="primary" id="clipboard-use">添加下载</button><button type="button" class="icon-button" id="clipboard-dismiss" title="忽略">×</button>`
  banner.classList.add('visible')
  banner.querySelector('#clipboard-use').addEventListener('click', async () => {
    const link = clipboardLink
    const inspected = clipboardPreview
    clipboardLink = null
    clipboardPreview = null
    renderClipboardBanner()
    if (!await openDialog()) return
    document.querySelector('#url').value = link
    document.querySelector('#download-kind').value = 'auto'
    ++previewGeneration
    clearTimeout(previewTimer)
    previewKey = currentPreviewKey()
    preview = inspected
    previewPromise = null
    previewError = ''
    manualName = false
    selectedFiles = inspected.kind === 'torrent' ? defaultTorrentSelection(inspected.files) : new Set()
    torrentTree = inspected.kind === 'torrent' ? buildTorrentTree(inspected.files, inspected.filename) : null
    expandedFolders = initialExpandedTorrentFolders(torrentTree)
    fileQuery = ''
    filePage = 0
    document.querySelector('#filename').value = inspected.filename || ''
    renderPreview()
  })
  banner.querySelector('#clipboard-dismiss').addEventListener('click', () => {
    clipboardLink = null
    clipboardPreview = null
    renderClipboardBanner()
  })
}

async function checkClipboard() {
  if (!clipboardMonitoring || !licenseActivated) return
  try {
    const text = await readText()
    if (text === clipboardLastText) return
    clipboardLastText = text
    const candidate = downloadLinkFromClipboard(text)
    const generation = ++clipboardGeneration
    clipboardLink = null
    clipboardPreview = null
    renderClipboardBanner()
    if (!candidate) return
    const inspected = await invoke('inspect_clipboard', { url: candidate })
    if (generation !== clipboardGeneration || !clipboardMonitoring || !licenseActivated || !inspected) return
    clipboardLink = candidate
    clipboardPreview = inspected
    renderClipboardBanner()
    if (!dialogOpen) {
      try {
        const window = getCurrentWindow()
        if (!await window.isFocused()) {
          await window.unminimize()
          await window.setFocus()
        }
      } catch { /* Windows 可能阻止后台窗口抢焦点，提示仍留在主界面。 */ }
    }
  } catch { /* 非文本剪贴板和临时占用无需提示。 */ }
}

function filteredJobs() {
  if (filter === 'active') return jobs.filter(j => ['downloading', 'queued', 'pausing', 'paused'].includes(j.status))
  if (filter === 'done') return jobs.filter(j => j.status === 'completed')
  if (filter === 'all') return jobs
  return jobs.filter(j => categoryOf(j) === filter)
}

function renderPage() {
  document.querySelectorAll('.page').forEach(el => el.classList.toggle('active', el.id === `${page}-page`))
  document.querySelectorAll('.nav-item[data-page]').forEach(el => el.classList.toggle('selected', el.dataset.page === page))
  document.querySelectorAll('.nav-item[data-filter]').forEach(el => el.classList.toggle('selected', page === 'tasks' && el.dataset.filter === filter))
  renderJobs()
}

function renderJobs() {
  const list = document.querySelector('#job-list')
  const current = filteredJobs()
  const existingIds = new Set(jobs.map(job => job.id))
  for (const id of selectedJobIds) if (!existingIds.has(id)) selectedJobIds.delete(id)
  const selected = current.filter(job => selectedJobIds.has(job.id))
  const selectAll = document.querySelector('#select-all')
  selectAll.checked = current.length > 0 && selected.length === current.length
  selectAll.indeterminate = selected.length > 0 && selected.length < current.length
  selectAll.disabled = current.length === 0
  for (const key of Object.keys(categoryLabels)) {
    const count = key === 'all' ? jobs.length : key === 'active' ? jobs.filter(j => ['downloading', 'queued', 'pausing', 'paused'].includes(j.status)).length : key === 'done' ? jobs.filter(j => j.status === 'completed').length : jobs.filter(j => categoryOf(j) === key).length
    document.querySelector(`#count-${key}`).textContent = count
  }
  document.querySelector('#page-title').textContent = categoryLabels[filter]
  document.querySelector('#page-subtitle').textContent = filter === 'all' ? '管理下载任务与文件。' : `查看${categoryLabels[filter]}的任务。`
  document.querySelector('#summary-count').textContent = `${current.length} 个任务`
  document.querySelector('#status-count').textContent = `共 ${jobs.length} 个任务`
  document.querySelector('#status-speed').textContent = `↓ ${formatBytes(jobs.reduce((sum, j) => sum + (j.status === 'downloading' ? j.speed || 0 : 0), 0))}/s`
  document.querySelector('#status-hint').textContent = jobs.some(j => j.status === 'downloading') ? '正在下载' : '就绪'
  document.querySelector('#selection-caption').textContent = selected.length === 1 ? `已选：${selected[0].filename}` : selected.length ? `已选 ${selected.length} 个任务` : '未选择任务'
  document.querySelector('#toolbar-pause').disabled = !selected.some(job => ['downloading', 'queued'].includes(job.status))
  document.querySelector('#toolbar-resume').disabled = !selected.some(job => ['paused', 'error'].includes(job.status))
  document.querySelector('#toolbar-pause-all').disabled = !jobs.some(j => ['downloading', 'queued'].includes(j.status))
  document.querySelector('#toolbar-delete').disabled = !selected.length || selected.some(job => ['downloading', 'queued', 'pausing'].includes(job.status))
  document.querySelector('#toolbar-open').disabled = selected.length !== 1 || selected[0].status !== 'completed'
  document.querySelector('#toolbar-folder').disabled = selected.length !== 1
  if (page !== 'tasks') return
  if (!current.length) {
    list.innerHTML = `<div class="empty"><h3>${filter === 'all' ? '还没有下载任务' : '这里还没有任务'}</h3><p>${filter === 'all' ? '点击上方“添加下载”开始下载。' : '任务状态或文件类型符合时会显示在这里。'}</p></div>`
    return
  }
  list.innerHTML = current.map(j => {
    const { percent, unknown } = progressState(j)
    return `<article class="job ${selectedJobIds.has(j.id) ? 'selected' : ''}" data-job-id="${j.id}" tabindex="0">
      <input class="job-select" type="checkbox" aria-label="选择 ${escapeHtml(j.filename)}" data-select-id="${j.id}" ${selectedJobIds.has(j.id) ? 'checked' : ''}>
      <div class="job-file"><strong class="file-name" title="${escapeHtml(j.filename)}">${escapeHtml(j.filename)}</strong></div>
      <span class="job-size" title="${j.kind === 'video' && j.status !== 'completed' ? '下载源大小；转码后以最终文件为准' : `已下载 ${formatBytes(j.downloaded)}`}">${j.kind === 'video' && j.status !== 'completed' && j.total != null ? `源 ${formatBytes(j.total)}` : formatBytes(j.total)}</span>
      <span class="job-status ${j.status}" title="${escapeHtml(j.error || j.phase || '')}">${escapeHtml(j.status === 'downloading' ? j.phase || '下载中' : labels[j.status] || j.status)}</span>
      <div class="job-progress">${j.status === 'completed' ? '' : unknown ? '<small>未知大小</small>' : `<div class="progress"><span style="width:${percent}%" class="${j.status}"></span></div><small>${percent}%</small>`}</div>
      <span class="job-speed">${j.status === 'downloading' && j.speed ? `${formatBytes(j.speed)}/s` : ''}</span>
      <button type="button" class="job-detail-button" data-detail-id="${j.id}" title="查看下载详情">详情</button>
    </article>`
  }).join('')
}

async function performAction(action, id) {
  if (action === 'remove') {
    const job = jobs.find(j => j.id === id)
    if (job) openDeleteDialog([job])
    return
  }
  if (action === 'resume') {
    const job = jobs.find(j => j.id === id)
    if (job?.kind === 'http' && expiredSignedLink(job.url)) {
      openDetails(id)
      showToast('下载链接已过期，请在详情中更换同一文件的新链接', true)
      return
    }
  }
  try {
    await invoke(`${action}_download`, { id })
    await refresh()
  } catch (error) { showToast(String(error), true) }
}

function openDeleteDialog(selected) {
  if (!selected.length || removalBusy) return
  if (selected.some(job => ['downloading', 'queued', 'pausing'].includes(job.status))) {
    showToast('请先暂停勾选的运行中任务', true)
    return
  }
  pendingRemoval = selected.map(job => job.id)
  document.querySelector('#delete-title').textContent = `确认删除 ${selected.length} 个任务？`
  document.querySelector('#delete-files').checked = false
  const backdrop = document.querySelector('#delete-backdrop')
  backdrop.classList.add('open')
  backdrop.setAttribute('aria-hidden', 'false')
  document.querySelector('#delete-cancel').focus()
}

function closeDeleteDialog() {
  if (removalBusy) return
  pendingRemoval = null
  const backdrop = document.querySelector('#delete-backdrop')
  backdrop.classList.remove('open')
  backdrop.setAttribute('aria-hidden', 'true')
}

async function performSelectedAction(action) {
  const selected = filteredJobs().filter(job => selectedJobIds.has(job.id))
  const eligible = action === 'pause' ? selected.filter(job => ['downloading', 'queued'].includes(job.status))
    : action === 'resume' ? selected.filter(job => ['paused', 'error'].includes(job.status))
      : selected
  if (!eligible.length) return
  if (action === 'resume') {
    const expired = eligible.find(job => job.kind === 'http' && expiredSignedLink(job.url))
    if (expired) {
      openDetails(expired.id)
      showToast('下载链接已过期，请在详情中更换同一文件的新链接', true)
      return
    }
  }
  if (action === 'remove') {
    openDeleteDialog(eligible)
    return
  }
  let succeeded = 0
  const failures = []
  for (const job of eligible) {
    try {
      await invoke(`${action}_download`, { id: job.id })
      succeeded++
    } catch (error) { failures.push(String(error)) }
  }
  await refresh()
  const verb = { pause: '暂停', resume: '继续', remove: '删除' }[action]
  showToast(`已${verb} ${succeeded} 个任务${failures.length ? `，${failures.length} 个失败：${failures[0]}` : ''}`, failures.length > 0)
}

async function confirmDelete() {
  if (!pendingRemoval?.length || removalBusy) return
  removalBusy = true
  const ids = [...pendingRemoval]
  const deleteFiles = document.querySelector('#delete-files').checked
  document.querySelector('#delete-confirm').disabled = true
  document.querySelector('#delete-cancel').disabled = true
  let succeeded = 0
  const failures = []
  try {
    for (const id of ids) {
      try {
        await invoke('remove_download', { id, deleteFiles })
        selectedJobIds.delete(id)
        succeeded++
      } catch (error) { failures.push(String(error)) }
    }
    await refresh()
    showToast(`已删除 ${succeeded} 个任务${deleteFiles ? '及其本地文件' : '，本地文件已保留'}${failures.length ? `；${failures.length} 个失败：${failures[0]}` : ''}`, failures.length > 0)
  } finally {
    removalBusy = false
    document.querySelector('#delete-confirm').disabled = false
    document.querySelector('#delete-cancel').disabled = false
    closeDeleteDialog()
  }
}

async function refresh() {
  try {
    const nextJobs = await invoke('list_downloads')
    const snapshot = JSON.stringify(nextJobs)
    if (snapshot === lastJobsSnapshot) return
    jobs = nextJobs
    lastJobsSnapshot = snapshot
    renderJobs()
    renderDetails()
  }
  catch (e) { showToast(`读取任务失败：${e}`, true) }
}

function openDetails(id) {
  if (!jobs.some(job => job.id === id)) return
  detailJobId = id
  document.querySelector('#details-replace-form').hidden = true
  const backdrop = document.querySelector('#details-backdrop')
  backdrop.classList.add('open')
  backdrop.setAttribute('aria-hidden', 'false')
  renderDetails()
  document.querySelector('#details-close').focus()
}

function closeDetails() {
  detailJobId = null
  const backdrop = document.querySelector('#details-backdrop')
  backdrop.classList.remove('open')
  backdrop.setAttribute('aria-hidden', 'true')
}

function renderDetails() {
  if (!detailJobId) return
  const job = jobs.find(item => item.id === detailJobId)
  if (!job) { closeDetails(); return }
  const { percent, unknown, indeterminate: activeUnknown } = progressState(job)
  document.querySelector('#details-name').textContent = job.filename
  document.querySelector('#details-percent').textContent = unknown ? '未知大小' : `${percent}%`
  const blocks = document.querySelector('#details-blocks')
  const blockKey = `${job.id}:${activeUnknown ? 'unknown-running' : unknown ? 'unknown-static' : percent}`
  blocks.classList.toggle('indeterminate', activeUnknown)
  if (blocks.dataset.key !== blockKey) {
    blocks.innerHTML = progressBlocks(job.id, percent ?? 0, activeUnknown)
    blocks.dataset.key = blockKey
  }
  document.querySelector('#details-size').textContent = job.kind === 'video' && job.status !== 'completed'
    ? `${formatBytes(job.downloaded)} / 源 ${formatBytes(job.total)}`
    : `${formatBytes(job.downloaded)} / ${formatBytes(job.total)}`
  document.querySelector('#details-created').textContent = formatTime(job.createdAt)
  document.querySelector('#details-completed').textContent = formatTime(job.completedAt)
  document.querySelector('#details-source').textContent = job.url
  const expired = job.kind === 'http' ? expiredSignedLink(job.url) : null
  const errorField = document.querySelector('#details-error-field')
  errorField.hidden = !job.error && !expired
  document.querySelector('#details-error').textContent = expired
    ? `下载链接已于 ${expired.toLocaleString()} 过期。${job.error ? `服务器错误：${job.error}` : ''}请获取同一文件的新链接。`
    : job.error || ''
  document.querySelector('#details-replace-field').hidden = job.kind !== 'http' || !['paused', 'error'].includes(job.status)
}

async function ensureActivated() {
  if (licenseActivated) return true
  try {
    if ((await invoke('license_status')).activated) { licenseActivated = true; return true }
    showToast('请先激活 LDM Fast', true)
    openLicenseDialog()
  } catch (error) { showToast(`读取激活状态失败：${error}`, true) }
  return false
}

async function openDialog() {
  if (!await ensureActivated()) return false
  dialogOpen = true
  document.querySelector('#dialog').classList.add('open')
  renderClipboardBanner()
  document.querySelector('#url').focus()
  return true
}
function closeDialog() {
  if (busy) return
  dialogOpen = false
  document.querySelector('#dialog').classList.remove('open')
  renderClipboardBanner()
}

function currentPreviewKey() {
  return `${document.querySelector('#download-kind').value}\n${document.querySelector('#url').value.trim()}`
}

function updateTorrentSummary() {
  if (!preview || preview.kind !== 'torrent') return
  const count = selectedFiles.size
  const bytes = preview.files.reduce((sum, file, index) => sum + (selectedFiles.has(index) ? file.size : 0), 0)
  document.querySelector('#toggle-files').textContent = count === preview.files.filter(file => !isPaddingFile(file.name)).length ? '取消全选' : '全选'
  document.querySelector('#selected-summary').textContent = `已选 ${count} / ${preview.files.length} 个文件 · ${formatBytes(bytes)}`
  document.querySelectorAll('#torrent-file-list [data-folder-check]').forEach(input => {
    const indices = torrentTree.nodes[Number(input.dataset.folderCheck)].indices.filter(index => !isPaddingFile(preview.files[index].name))
    const selected = indices.filter(index => selectedFiles.has(index)).length
    input.checked = indices.length > 0 && selected === indices.length
    input.indeterminate = selected > 0 && selected < indices.length
    input.disabled = indices.length === 0
  })
  document.querySelectorAll('.torrent-categories [data-select-category]').forEach(input => {
    const video = input.dataset.selectCategory === 'video'
    const indices = preview.files.map((file, index) => ({ file, index })).filter(({ file }) => !isPaddingFile(file.name) && isVideoFile(file.name) === video).map(({ index }) => index)
    const selected = indices.filter(index => selectedFiles.has(index)).length
    input.checked = indices.length > 0 && selected === indices.length
    input.indeterminate = selected > 0 && selected < indices.length
    input.disabled = indices.length === 0
  })
}

function renderTorrentFileList() {
  if (!preview || preview.kind !== 'torrent') return
  const query = fileQuery.trim().toLocaleLowerCase()
  const fileRow = (index, name, depth, fullName) => {
    const file = preview.files[index]
    const padding = isPaddingFile(file.name)
    return `<label class="torrent-file torrent-tree-row ${padding ? 'torrent-padding' : ''}" style="--depth:${depth}"><input type="checkbox" data-file-index="${index}" ${selectedFiles.has(index) ? 'checked' : ''} ${padding ? 'disabled' : ''}><span class="torrent-type" aria-hidden="true">${isVideoFile(name) ? '▣' : '▤'}</span><span title="${escapeHtml(fullName)}">${escapeHtml(name)}</span><small>${formatBytes(file.size)}</small></label>`
  }
  let html = ''
  let pages = 1
  let matchingCount = preview.files.length
  if (query) {
    const matching = preview.files.map((file, index) => ({ file, index })).filter(({ file }) => file.name.toLocaleLowerCase().includes(query))
    matchingCount = matching.length
    pages = Math.max(1, Math.ceil(matching.length / FILES_PER_PAGE))
    filePage = Math.min(filePage, pages - 1)
    html = matching.slice(filePage * FILES_PER_PAGE, (filePage + 1) * FILES_PER_PAGE)
      .map(({ file, index }) => fileRow(index, file.name, 0, file.name)).join('')
  } else {
    const folderRow = node => `<div class="torrent-tree-row torrent-folder" style="--depth:${node.depth}"><button type="button" class="torrent-expand" data-folder-expand="${node.id}" aria-label="${expandedFolders.has(node.id) ? '收起' : '展开'}文件夹">${expandedFolders.has(node.id) ? '▾' : '▸'}</button><input type="checkbox" data-folder-check="${node.id}"><span class="torrent-type" aria-hidden="true">▣</span><strong title="${escapeHtml(node.name)}">${escapeHtml(node.id === 0 ? document.querySelector('#filename').value.trim() || node.name : node.name)}</strong></div>`
    const walk = node => {
      html += folderRow(node)
      if (!expandedFolders.has(node.id)) return
      for (const folder of node.folders.values()) walk(folder)
      for (const file of node.files) html += fileRow(file.index, file.name, node.depth + 1, preview.files[file.index].name)
    }
    walk(torrentTree.root)
  }
  document.querySelector('#torrent-file-list').innerHTML = html || '<div class="torrent-empty">没有匹配的文件</div>'
  const pagination = document.querySelector('#file-pagination')
  pagination.hidden = !query || pages <= 1
  document.querySelector('#file-page-info').textContent = `${filePage + 1} / ${pages} 页 · ${matchingCount} 个文件`
  document.querySelector('#file-prev').disabled = filePage === 0
  document.querySelector('#file-next').disabled = filePage >= pages - 1
  updateTorrentSummary()
}

function renderPreview() {
  const box = document.querySelector('#download-preview')
  document.querySelector('#download-form').classList.toggle('torrent-preview', preview?.kind === 'torrent')
  const nameLabel = document.querySelector('#save-name-label')
  nameLabel.firstChild.textContent = preview?.kind === 'torrent' ? '保存文件夹名 ' : '保存文件名 '
  nameLabel.querySelector('span').textContent = preview?.kind === 'torrent' ? '文件夹内保留种子目录结构' : '自动获取后仍可修改'
  if (previewPromise) {
    box.innerHTML = '<div class="preview-status">正在读取文件信息…磁力链需要先从 Peer 获取文件列表。</div>'
    return
  }
  if (previewError) {
    box.innerHTML = `<div class="preview-status error">${escapeHtml(previewError)} <button type="button" id="retry-preview" class="subtle">重试</button></div>`
    box.querySelector('#retry-preview').addEventListener('click', runPreview)
    return
  }
  if (preview?.kind === 'torrent') {
    const total = preview.files.reduce((sum, file) => sum + file.size, 0)
    box.innerHTML = `<div class="preview-heading"><strong>种子文件 ${preview.files.length} 个 · ${formatBytes(total)}</strong><button type="button" id="toggle-files" class="subtle"></button></div>
      <input id="file-search" type="search" placeholder="搜索种子内的文件" value="${escapeHtml(fileQuery)}" aria-label="搜索种子文件">
      <div class="torrent-categories"><label><input type="checkbox" data-select-category="video"> 视频</label><label><input type="checkbox" data-select-category="other"> 其他</label></div>
      <div class="torrent-file-list" id="torrent-file-list"></div>
      <div class="preview-pagination" id="file-pagination"><button type="button" id="file-prev" class="outline">上一页</button><span id="file-page-info"></span><button type="button" id="file-next" class="outline">下一页</button></div>
      <div class="preview-status" id="selected-summary"></div>`
    box.querySelector('#toggle-files').addEventListener('click', () => {
      const available = preview.files.map((file, index) => isPaddingFile(file.name) ? null : index).filter(index => index !== null)
      selectedFiles = selectedFiles.size === available.length ? new Set() : new Set(available)
      renderTorrentFileList()
    })
    box.querySelector('.torrent-categories').addEventListener('change', event => {
      const category = event.target.closest('[data-select-category]')?.dataset.selectCategory
      if (!category) return
      const indices = preview.files.map((file, index) => ({ file, index })).filter(({ file }) => !isPaddingFile(file.name) && (isVideoFile(file.name) === (category === 'video'))).map(({ index }) => index)
      for (const index of indices) event.target.checked ? selectedFiles.add(index) : selectedFiles.delete(index)
      renderTorrentFileList()
    })
    box.querySelector('#file-search').addEventListener('input', event => {
      fileQuery = event.target.value
      filePage = 0
      renderTorrentFileList()
    })
    box.querySelector('#file-prev').addEventListener('click', () => { filePage--; renderTorrentFileList() })
    box.querySelector('#file-next').addEventListener('click', () => { filePage++; renderTorrentFileList() })
    box.querySelector('#torrent-file-list').addEventListener('change', event => {
      const input = event.target.closest('[data-file-index]')
      if (input) {
        const index = Number(input.dataset.fileIndex)
        if (input.checked) selectedFiles.add(index)
        else selectedFiles.delete(index)
      } else if (event.target.matches('[data-folder-check]')) {
        const folder = torrentTree.nodes[Number(event.target.dataset.folderCheck)]
        for (const index of folder.indices) {
          if (isPaddingFile(preview.files[index].name)) continue
          if (event.target.checked) selectedFiles.add(index)
          else selectedFiles.delete(index)
        }
        renderTorrentFileList()
        return
      }
      updateTorrentSummary()
    })
    box.querySelector('#torrent-file-list').addEventListener('click', event => {
      const toggle = event.target.closest('[data-folder-expand]')
      if (!toggle) return
      const id = Number(toggle.dataset.folderExpand)
      if (expandedFolders.has(id)) expandedFolders.delete(id)
      else expandedFolders.add(id)
      renderTorrentFileList()
    })
    renderTorrentFileList()
    updateTorrentSummary()
    return
  }
  box.innerHTML = preview?.filename ? '<div class="preview-status">已获取文件名，可以在上方修改。</div>' : ''
}

function runPreview() {
  clearTimeout(previewTimer)
  const key = currentPreviewKey()
  const source = document.querySelector('#url').value.trim()
  if (!source) return Promise.resolve(null)
  const generation = ++previewGeneration
  previewKey = key
  preview = null
  previewError = ''
  selectedFiles = new Set()
  torrentTree = null
  fileQuery = ''
  filePage = 0
  previewPromise = invoke('inspect_download', { url: source, kind: document.querySelector('#download-kind').value })
    .then(result => {
      if (generation !== previewGeneration) return null
      preview = result
      selectedFiles = result.kind === 'torrent' ? defaultTorrentSelection(result.files) : new Set()
      torrentTree = result.kind === 'torrent' ? buildTorrentTree(result.files, result.filename) : null
      expandedFolders = initialExpandedTorrentFolders(torrentTree)
      if (!manualName && result.filename) document.querySelector('#filename').value = result.filename
      return result
    })
    .catch(error => {
      if (generation === previewGeneration) previewError = String(error)
      return null
    })
    .finally(() => {
      if (generation === previewGeneration) {
        previewPromise = null
        renderPreview()
      }
    })
  renderPreview()
  return previewPromise
}

function schedulePreview() {
  ++previewGeneration
  clearTimeout(previewTimer)
  preview = null
  previewKey = ''
  previewPromise = null
  previewError = ''
  selectedFiles = new Set()
  torrentTree = null
  manualName = false
  document.querySelector('#filename').value = ''
  renderPreview()
  if (document.querySelector('#url').value.trim()) previewTimer = setTimeout(runPreview, 550)
}

app.innerHTML = layout
initLanguage(app)

const taskTable = document.querySelector('#task-table')
let columnWeights = { ...defaultColumnWeights }
try {
  const saved = JSON.parse(localStorage.getItem('ldm-task-column-ratios-v2') || '{}')
  if (columnKeys.every(key => Number.isFinite(saved[key]) && saved[key] > 0)) columnWeights = saved
} catch { /* 使用默认列宽 */ }
let columnWidths = {}

function applyTaskColumns() {
  if (!taskTable.clientWidth) return
  columnWidths = fitColumns(taskTable.clientWidth - 70, columnWeights)
  for (const key of columnKeys) taskTable.style.setProperty(`--col-${key}`, `${columnWidths[key]}px`)
}
applyTaskColumns()
new ResizeObserver(applyTaskColumns).observe(taskTable)

document.querySelector('.list-head').addEventListener('pointerdown', event => {
  const handle = event.target.closest('[data-resize-column]')
  if (!handle) return
  event.preventDefault()
  const key = handle.dataset.resizeColumn
  const startX = event.clientX
  const startWidths = { ...columnWidths }
  handle.setPointerCapture(event.pointerId)
  handle.classList.add('dragging')
  document.body.classList.add('resizing-columns')
  const move = moveEvent => {
    columnWidths = resizeAdjacentColumns(startWidths, key, moveEvent.clientX - startX)
    for (const name of columnKeys) taskTable.style.setProperty(`--col-${name}`, `${columnWidths[name]}px`)
  }
  const end = () => {
    document.removeEventListener('pointermove', move)
    document.removeEventListener('pointerup', end)
    document.removeEventListener('pointercancel', end)
    handle.classList.remove('dragging')
    document.body.classList.remove('resizing-columns')
    columnWeights = { ...columnWidths }
    try { localStorage.setItem('ldm-task-column-ratios-v2', JSON.stringify(columnWeights)) } catch { /* 存储不可用时仅保留本次调整 */ }
  }
  document.addEventListener('pointermove', move)
  document.addEventListener('pointerup', end)
  document.addEventListener('pointercancel', end)
})

const jobContextMenu = document.querySelector('#job-context-menu')
const editContextMenu = document.querySelector('#edit-context-menu')
let contextJobId = null
let editContextTarget = null
let editContextSelection = null
function hideJobContextMenu() {
  jobContextMenu.hidden = true
  contextJobId = null
}
function hideEditContextMenu() {
  editContextMenu.hidden = true
  editContextTarget = null
  editContextSelection = null
}
function textSelection(input) {
  try {
    const { selectionStart, selectionEnd } = input
    return Number.isInteger(selectionStart) && Number.isInteger(selectionEnd) ? [selectionStart, selectionEnd] : null
  }
  catch { return null } // Number inputs do not expose selection positions.
}
function restoreTextSelection(input, selection) {
  input.focus()
  if (selection) input.setSelectionRange(...selection)
}
function replaceSelectedText(input, selection, value) {
  restoreTextSelection(input, selection)
  if (!selection) input.value = value
  else {
    if (document.execCommand(value ? 'insertText' : 'delete', false, value)) return
    input.setRangeText(value, ...selection, 'end')
  }
  input.dispatchEvent(new Event('input', { bubbles: true }))
}
function positionContextMenu(menu, event) {
  menu.hidden = false
  menu.style.left = `${Math.max(4, Math.min(event.clientX, window.innerWidth - menu.offsetWidth - 4))}px`
  menu.style.top = `${Math.max(4, Math.min(event.clientY, window.innerHeight - menu.offsetHeight - 4))}px`
}
document.addEventListener('contextmenu', event => {
  const input = event.target.closest('input:not([type="checkbox"]):not([type="radio"]):not([type="hidden"]), textarea')
  if (input) {
    event.preventDefault()
    hideJobContextMenu()
    hideEditContextMenu()
    editContextTarget = input
    editContextSelection = textSelection(input)
    const selected = editContextSelection ? editContextSelection[0] !== editContextSelection[1] : Boolean(input.value)
    const canEdit = !input.disabled && !input.readOnly
    editContextMenu.querySelector('[data-edit-action="cut"]').disabled = !canEdit || !selected
    editContextMenu.querySelector('[data-edit-action="copy"]').disabled = !selected
    editContextMenu.querySelector('[data-edit-action="paste"]').disabled = !canEdit
    editContextMenu.querySelector('[data-edit-action="undo"]').disabled = !canEdit
    editContextMenu.querySelector('[data-edit-action="redo"]').disabled = !canEdit
    editContextMenu.querySelector('[data-edit-action="select-all"]').disabled = !input.value
    positionContextMenu(editContextMenu, event)
    return
  }
  hideEditContextMenu()
  const row = event.target.closest('#job-list [data-job-id]')
  if (row) {
    event.preventDefault()
    const job = jobs.find(item => item.id === row.dataset.jobId)
    if (!job) return
    contextJobId = job.id
    selectedJobIds = new Set([job.id])
    renderJobs()
    jobContextMenu.querySelector('[data-context-action="open"]').disabled = job.status !== 'completed'
    jobContextMenu.querySelector('[data-context-action="resume"]').hidden = !['paused', 'error'].includes(job.status)
    jobContextMenu.querySelector('[data-context-action="pause"]').hidden = !['downloading', 'queued'].includes(job.status)
    jobContextMenu.querySelector('[data-context-action="remove"]').disabled = ['downloading', 'queued', 'pausing'].includes(job.status)
    positionContextMenu(jobContextMenu, event)
  } else {
    event.preventDefault()
    hideJobContextMenu()
  }
})
editContextMenu.addEventListener('pointerdown', event => { if (event.target.closest('button')) event.preventDefault() })
editContextMenu.addEventListener('click', async event => {
  const button = event.target.closest('[data-edit-action]')
  if (!button || button.disabled || !editContextTarget) return
  const action = button.dataset.editAction
  const input = editContextTarget
  const selection = editContextSelection
  hideEditContextMenu()
  restoreTextSelection(input, selection)
  if (action === 'select-all') {
    input.select()
    return
  }
  if (action === 'undo' || action === 'redo') {
    document.execCommand(action)
    return
  }
  if (action === 'paste') {
    try { replaceSelectedText(input, selection, await readText()) }
    catch (error) { showToast(String(error), true) }
    return
  }
  const selected = selection ? input.value.slice(...selection) : input.value
  try {
    await writeText(selected)
    if (action === 'cut') replaceSelectedText(input, selection, '')
  } catch (error) { showToast(String(error), true) }
})
jobContextMenu.addEventListener('click', async event => {
  const action = event.target.closest('[data-context-action]')?.dataset.contextAction
  const id = contextJobId
  hideJobContextMenu()
  if (!action || !id) return
  if (action === 'properties') { openDetails(id); return }
  if (action === 'remove') {
    const job = jobs.find(item => item.id === id)
    if (job) openDeleteDialog([job])
    return
  }
  if (action === 'pause' || action === 'resume') { await performAction(action, id); return }
  try { await invoke(action === 'open' ? 'open_download' : 'open_download_folder', { id }) }
  catch (error) { showToast(String(error), true) }
})
document.addEventListener('click', event => {
  if (!jobContextMenu.contains(event.target)) hideJobContextMenu()
  if (!editContextMenu.contains(event.target)) hideEditContextMenu()
})
document.addEventListener('scroll', () => { hideJobContextMenu(); hideEditContextMenu() }, true)

document.querySelector('#new').addEventListener('click', openDialog)
document.querySelector('#refresh').addEventListener('click', refresh)
document.querySelector('#close').addEventListener('click', closeDialog)
document.querySelector('#cancel').addEventListener('click', closeDialog)
document.querySelector('#url').addEventListener('input', schedulePreview)
document.querySelector('#download-kind').addEventListener('change', schedulePreview)
document.querySelector('#filename').addEventListener('input', () => {
  manualName = true
  if (preview?.kind === 'torrent' && !fileQuery) {
    const rootLabel = document.querySelector('#torrent-file-list .torrent-folder strong')
    if (rootLabel) rootLabel.textContent = document.querySelector('#filename').value.trim() || torrentTree.root.name
  }
})
document.querySelector('#import-torrent').addEventListener('click', async () => {
  try {
    const path = await open({ multiple: false, directory: false, filters: [{ name: 'BT 种子文件', extensions: ['torrent'] }] })
    if (!path) return
    document.querySelector('#url').value = path
    document.querySelector('#download-kind').value = 'auto'
    schedulePreview()
  } catch (error) { showToast(`导入种子失败：${error}`, true) }
})
async function loadSettings() {
  try {
    const settings = await invoke('get_settings')
    document.querySelector('#settings-connections').value = String(settings.connections)
    document.querySelector('#settings-auto-connections').checked = settings.autoConnections === true
    syncConnectionInput()
    document.querySelector('#settings-max-active').value = String(settings.maxActiveJobs)
    document.querySelector('#settings-speed-limit').value = String(settings.speedLimitKib)
    document.querySelector('#settings-directory').value = await invoke('default_directory')
    document.querySelector('#settings-clipboard').checked = settings.clipboardMonitoring !== false
    const proxy = settings.proxy || {}
    document.querySelector('#settings-proxy-enabled').checked = proxy.enabled === true
    document.querySelector('#settings-proxy-kind').value = proxy.kind || 'http'
    document.querySelector('#settings-proxy-host').value = proxy.host || ''
    document.querySelector('#settings-proxy-port').value = proxy.port || ''
    document.querySelector('#settings-proxy-username').value = proxy.username || ''
    document.querySelector('#settings-proxy-password').value = proxy.password || ''
    syncProxyInputs()
    await loadLicenseStatus()
    const bridge = await invoke('bridge_info')
    document.querySelector('#bridge-token').value = bridge.token
    document.querySelector('#bridge-status').textContent = bridge.online ? '本机接入服务已启动' : '本机接入服务尚未启动，请重开软件'
    await loadComponents()
  } catch (error) { showToast(String(error), true) }
}

document.querySelector('#download-extension').addEventListener('click', async () => {
  try { await invoke('open_extension_download', { english: document.documentElement.lang.startsWith('en') }) }
  catch (error) { showToast(String(error), true) }
})
document.querySelector('#copy-bridge-token').addEventListener('click', async () => {
  try {
    await writeText(document.querySelector('#bridge-token').value)
    showToast('配对码已复制')
  } catch (error) { showToast(`复制配对码失败：${error}`, true) }
})

function syncConnectionInput() {
  document.querySelector('#settings-connections').disabled = document.querySelector('#settings-auto-connections').checked
}

document.querySelector('#settings-auto-connections').addEventListener('change', syncConnectionInput)

function syncProxyInputs() {
  const enabled = document.querySelector('#settings-proxy-enabled').checked
  document.querySelectorAll('.proxy-fields input, .proxy-fields select').forEach(input => { input.disabled = !enabled })
}
document.querySelector('#settings-proxy-enabled').addEventListener('change', syncProxyInputs)

async function loadComponents() {
  const generation = ++componentStatusGeneration
  try {
    const components = await invoke('component_status')
    if (generation !== componentStatusGeneration) return
    for (const item of components) if (item.installed) componentErrors.delete(item.name)
    componentStatuses = components
    renderComponents()
  } catch (error) { showToast(`读取组件状态失败：${error}`, true) }
}

function renderComponents() {
  const missing = componentStatuses.filter(item => !item.installed)
  const outdated = missing.filter(item => item.outdated)
  const componentStatus = document.querySelector('#component-status')
  componentStatus.textContent = installingComponents.size ? `组件安装中 ${installingComponents.size}`
    : outdated.length ? `组件有更新 ${outdated.length}` : missing.length ? `组件未安装 ${missing.length}` : '组件正常'
  componentStatus.classList.toggle('available', missing.length > 0)
  const settingsContent = componentStatuses.map(item => {
    const pending = installingComponents.has(item.name)
    const error = componentErrors.get(item.name)
    const status = pending ? '安装中…' : error ? `安装失败：${error}` : item.installed ? '组件正常' : item.outdated ? '组件有更新' : '未安装'
    const action = item.installed ? '已就绪' : pending ? '安装中' : item.outdated ? '更新' : '安装'
    return `<div class="component"><div><strong>${escapeHtml(componentNames[item.name] || item.name)}</strong><small class="${error && !pending ? 'error' : ''}" title="${escapeHtml(status)}">${escapeHtml(status)}</small></div><button type="button" class="outline" data-component="${escapeHtml(item.name)}" ${item.installed || pending ? 'disabled' : ''}>${action}</button></div>`
  }).join('')
  const dialogContent = componentStatuses.map(item => {
    const pending = installingComponents.has(item.name)
    const error = componentErrors.get(item.name)
    const status = pending ? '安装中…' : error ? '安装失败 · 点击重试' : item.installed ? '组件正常' : item.outdated ? '组件有更新' : '组件未安装'
    const title = componentNames[item.name] || item.name
    return `<button type="button" class="component-pick ${error && !pending ? 'error' : ''}" data-component="${escapeHtml(item.name)}" aria-label="${escapeHtml(title)}：${escapeHtml(status)}" title="${escapeHtml(error || status)}" ${item.installed || pending ? 'disabled' : ''}><strong>${escapeHtml(title)}</strong><small>${escapeHtml(status)}</small></button>`
  }).join('')
  document.querySelector('#component-list').innerHTML = settingsContent
  document.querySelector('#component-dialog-list').innerHTML = dialogContent
  const available = componentStatuses.some(item => !item.installed && !installingComponents.has(item.name))
  for (const id of ['#settings-install-all', '#component-install-all']) {
    const button = document.querySelector(id)
    button.disabled = !available
    button.textContent = installingComponents.size && !available ? '安装中' : installingComponents.size ? '安装剩余组件' : '一键安装'
  }
}

document.querySelector('#choose-directory').addEventListener('click', async () => {
  try {
    const path = await open({ multiple: false, directory: true })
    if (path) document.querySelector('#settings-directory').value = path
  } catch (error) { showToast(`选择目录失败：${error}`, true) }
})
document.querySelector('#choose-download-directory').addEventListener('click', async () => {
  try {
    const path = await open({ multiple: false, directory: true })
    if (path) document.querySelector('#directory').value = path
  } catch (error) { showToast(`选择目录失败：${error}`, true) }
})
function switchDouyinTab(tab) {
  document.querySelector('#douyin-parse-panel').hidden = tab !== 'parse'
  document.querySelector('#douyin-history-panel').hidden = tab !== 'history'
  document.querySelector('#douyin-tab-parse').classList.toggle('active', tab === 'parse')
  document.querySelector('#douyin-tab-history').classList.toggle('active', tab === 'history')
}

async function loadDouyinHistory() {
  const generation = ++douyinHistoryGeneration
  const site = activeToolSite
  try {
    const entries = await invoke(`list_${site}_history`)
    if (generation !== douyinHistoryGeneration || site !== activeToolSite) return
    douyinHistory = entries
    renderDouyinHistory()
  } catch (error) {
    if (generation === douyinHistoryGeneration && site === activeToolSite) {
      document.querySelector('#douyin-history-list').textContent = `读取解析历史失败：${error}`
    }
  }
}

function renderDouyinHistory() {
  document.querySelector('#douyin-history-count').textContent = `${douyinHistory.length} 条历史`
  document.querySelector('#douyin-clear-history').disabled = douyinHistory.length === 0
  const list = document.querySelector('#douyin-history-list')
  if (!douyinHistory.length) {
    list.innerHTML = '<div class="tool-history-empty">还没有解析历史。解析成功后会自动保存在这里。</div>'
    return
  }
  list.innerHTML = douyinHistory.map(entry => {
    const sizes = (entry.video.resolutions || []).map(item => item.width ? `${item.width}×${item.height}` : `${item.height} 高`).join('、')
    const saved = new Date(entry.savedAt).toLocaleString()
    return `<div class="tool-history-item" data-history-id="${escapeHtml(entry.id)}"><div class="tool-history-item-info"><strong title="${escapeHtml(entry.video.title)}">${escapeHtml(entry.video.title)}</strong><small>${escapeHtml(saved)} · ${escapeHtml(sizes || '清晰度未知')}</small></div><div class="tool-history-item-actions"><button type="button" class="outline" data-history-action="use">选择</button><button type="button" class="outline remove" data-history-action="remove">删除</button></div></div>`
  }).join('')
}

function showDouyinResult(result, fromHistory = false) {
  douyinPreview = result
  document.querySelector('#douyin-input').value = result.url
  document.querySelector('#douyin-title').textContent = result.video.title
  const duration = Number.isFinite(result.video.duration) ? ` · ${Math.floor(result.video.duration / 60)}:${String(result.video.duration % 60).padStart(2, '0')}` : ''
  document.querySelector('#douyin-meta').textContent = `${result.video.uploader || '作者未提供'}${duration}`
  document.querySelector('#douyin-filename').value = result.video.title
  const quality = document.querySelector('#douyin-quality')
  quality.replaceChildren()
  if (result.video.qualities.length) {
    for (const height of result.video.qualities) {
      const dimensions = result.video.resolutions.find(item => item.height === height)
      const label = dimensions?.width ? `${dimensions.width} × ${height}` : `${height} 高`
      quality.add(new Option(label, String(height)))
    }
    douyinStatus(fromHistory ? '已从解析历史选中，可直接下载' : `解析完成，找到 ${result.video.qualities.length} 档清晰度`)
  } else {
    quality.add(new Option('未提供分辨率 · 自动选择', ''))
    douyinStatus('来源未提供分辨率信息')
  }
  document.querySelector('#douyin-result').hidden = false
  switchDouyinTab('parse')
}

function closeDouyinDialog() {
  ++douyinGeneration
  ++douyinHistoryGeneration
  const backdrop = document.querySelector('#douyin-backdrop')
  backdrop.classList.remove('open')
  backdrop.setAttribute('aria-hidden', 'true')
  document.querySelector('#douyin-clear-prompt').hidden = true
}

function openVideoTool(site) {
  activeToolSite = site
  ++douyinGeneration
  ++douyinHistoryGeneration
  douyinPreview = null
  douyinHistory = []
  douyinBusy = false
  document.querySelector('#douyin-parse').disabled = false
  const tool = {
    douyin: { title: '抖音去水印', label: '抖音口令或分享链接', placeholder: '粘贴整段分享文案，例如：复制打开抖音… https://v.douyin.com/…/', note: '只使用解析到的无平台水印播放源；画面里原有的文字或标记不会被抹除。' },
    tiktok: { title: 'TikTok 去水印', label: 'TikTok 分享链接或分享文案', placeholder: '粘贴 TikTok 分享链接，例如：https://vt.tiktok.com/…/', note: '只使用解析到的无平台水印播放源；画面里原有的文字或标记不会被抹除。' },
    youtube: { title: 'YouTube 视频', label: 'YouTube 分享链接或视频链接', placeholder: '粘贴 YouTube 视频链接，例如：https://www.youtube.com/watch?v=WqsgEsKzm00', note: '仅解析公开视频；部分视频可能需要登录或受地区限制。' },
    x: { title: 'X 视频', label: 'X 帖子链接或分享文案', placeholder: '粘贴 X 帖子链接，例如：https://x.com/halfxai/status/2136105369546207293', note: '仅解析公开视频；部分帖子可能需要登录或受地区限制。' }
  }[site]
  document.querySelector('#douyin-dialog-title').textContent = tool.title
  document.querySelector('label[for="douyin-input"]').textContent = tool.label
  document.querySelector('#douyin-input').placeholder = tool.placeholder
  document.querySelector('#tool-source-note').textContent = tool.note
  document.querySelector('#douyin-input').value = ''
  document.querySelector('#douyin-result').hidden = true
  douyinStatus('')
  const backdrop = document.querySelector('#douyin-backdrop')
  backdrop.classList.add('open')
  backdrop.setAttribute('aria-hidden', 'false')
  switchDouyinTab('parse')
  loadDouyinHistory()
  document.querySelector('#douyin-input').focus()
}
document.querySelector('#open-douyin-tool').addEventListener('click', () => openVideoTool('douyin'))
document.querySelector('#open-tiktok-tool').addEventListener('click', () => openVideoTool('tiktok'))
document.querySelector('#open-youtube-tool').addEventListener('click', () => openVideoTool('youtube'))
document.querySelector('#open-x-tool').addEventListener('click', () => openVideoTool('x'))
document.querySelector('#douyin-close').addEventListener('click', closeDouyinDialog)
document.querySelector('#douyin-tab-parse').addEventListener('click', () => switchDouyinTab('parse'))
document.querySelector('#douyin-tab-history').addEventListener('click', () => {
  switchDouyinTab('history')
  loadDouyinHistory()
})
document.querySelector('#douyin-choose-directory').addEventListener('click', async () => {
  try {
    const path = await open({ multiple: false, directory: true })
    if (path) document.querySelector('#douyin-directory').value = path
  } catch (error) { showToast(`选择目录失败：${error}`, true) }
})

function douyinStatus(message, error = false) {
  const status = document.querySelector('#douyin-status')
  status.textContent = message
  status.classList.toggle('error', error)
}

document.querySelector('#douyin-input').addEventListener('input', () => {
  ++douyinGeneration
  douyinPreview = null
  document.querySelector('#douyin-result').hidden = true
  douyinStatus('')
})

document.querySelector('#douyin-form').addEventListener('submit', async event => {
  event.preventDefault()
  const input = document.querySelector('#douyin-input').value.trim()
  if (!input || douyinBusy) return
  const generation = ++douyinGeneration
  const site = activeToolSite
  const button = document.querySelector('#douyin-parse')
  douyinBusy = true
  button.disabled = true
  douyinPreview = null
  document.querySelector('#douyin-result').hidden = true
  douyinStatus('正在读取视频与清晰度…')
  try {
    const result = await invoke(`inspect_${site}`, { input })
    if (generation !== douyinGeneration || site !== activeToolSite) return
    showDouyinResult(result)
    loadDouyinHistory()
  } catch (error) {
    if (generation === douyinGeneration && site === activeToolSite) douyinStatus(String(error), true)
  } finally {
    if (generation === douyinGeneration) {
      douyinBusy = false
      button.disabled = false
    }
  }
})

document.querySelector('#douyin-download').addEventListener('click', async () => {
  if (!douyinPreview) return
  const button = document.querySelector('#douyin-download')
  button.disabled = true
  try {
    if (!await ensureActivated()) return
    await invoke(`add_${activeToolSite}_history_download`, {
      historyId: douyinPreview.historyId,
      filename: document.querySelector('#douyin-filename').value.trim() || douyinPreview.video.title,
      directory: document.querySelector('#douyin-directory').value.trim(),
      videoQuality: Number(document.querySelector('#douyin-quality').value) || null
    })
    closeDouyinDialog()
    filter = 'all'
    page = 'tasks'
    renderPage()
    await refresh()
    showToast(`${{ douyin: '抖音', tiktok: 'TikTok', youtube: 'YouTube', x: 'X' }[activeToolSite]}视频已加入下载任务`)
  } catch (error) {
    if (String(error).includes('清晰度已不可用')) {
      await loadDouyinHistory()
      const updated = douyinHistory.find(entry => entry.id === douyinPreview?.historyId)
      if (updated) showDouyinResult({ ...updated, historyId: updated.id }, true)
    }
    douyinStatus(String(error), true)
  }
  finally { button.disabled = false }
})
document.querySelector('#douyin-history-list').addEventListener('click', async event => {
  const button = event.target.closest('button[data-history-action]')
  if (!button) return
  const id = button.closest('[data-history-id]')?.dataset.historyId
  const entry = douyinHistory.find(item => item.id === id)
  if (!entry) return
  if (button.dataset.historyAction === 'use') {
    showDouyinResult({ ...entry, historyId: entry.id }, true)
    return
  }
  button.disabled = true
  try {
    await invoke(`remove_${activeToolSite}_history`, { id })
    if (douyinPreview?.historyId === id) {
      douyinPreview = null
      document.querySelector('#douyin-result').hidden = true
    }
    await loadDouyinHistory()
  } catch (error) { showToast(`删除解析历史失败：${error}`, true); button.disabled = false }
})
document.querySelector('#douyin-clear-history').addEventListener('click', () => {
  document.querySelector('#douyin-clear-prompt').hidden = false
})
document.querySelector('#douyin-clear-cancel').addEventListener('click', () => {
  document.querySelector('#douyin-clear-prompt').hidden = true
})
document.querySelector('#douyin-clear-confirm').addEventListener('click', async () => {
  const button = document.querySelector('#douyin-clear-confirm')
  button.disabled = true
  try {
    await invoke(`remove_${activeToolSite}_history`, { id: null })
    douyinPreview = null
    document.querySelector('#douyin-result').hidden = true
    document.querySelector('#douyin-clear-prompt').hidden = true
    await loadDouyinHistory()
    showToast('解析历史已清空')
  } catch (error) { showToast(`清空解析历史失败：${error}`, true) }
  finally { button.disabled = false }
})
document.querySelector('#settings-save').addEventListener('click', async () => {
  try {
    const connectionInput = document.querySelector('#settings-connections')
    const autoConnections = document.querySelector('#settings-auto-connections').checked
    const connectionCount = Number(connectionInput.value)
    const validConnectionCount = connectionInput.value.trim() && Number.isInteger(connectionCount) && connectionCount >= 1 && connectionCount <= 64
    if (!autoConnections && !validConnectionCount) {
      showToast('下载连接数请输入 1 到 64 的整数', true)
      connectionInput.focus()
      return
    }
    const nextClipboardMonitoring = document.querySelector('#settings-clipboard').checked
    const proxyEnabled = document.querySelector('#settings-proxy-enabled').checked
    const proxyPortInput = document.querySelector('#settings-proxy-port')
    const proxyPort = Number(proxyPortInput.value)
    if (proxyEnabled && (!Number.isInteger(proxyPort) || proxyPort < 1 || proxyPort > 65535)) {
      showToast('代理端口请输入 1 到 65535 的整数', true)
      proxyPortInput.focus()
      return
    }
    await invoke('save_settings', {
      connections: validConnectionCount ? connectionCount : 8,
      autoConnections,
      maxActiveJobs: Number(document.querySelector('#settings-max-active').value),
      speedLimitKib: Number(document.querySelector('#settings-speed-limit').value),
      defaultDirectory: document.querySelector('#settings-directory').value.trim(),
      clipboardMonitoring: nextClipboardMonitoring,
      proxy: {
        enabled: proxyEnabled,
        kind: document.querySelector('#settings-proxy-kind').value,
        host: document.querySelector('#settings-proxy-host').value.trim(),
        port: Number.isInteger(proxyPort) && proxyPort >= 0 && proxyPort <= 65535 ? proxyPort : 0,
        username: document.querySelector('#settings-proxy-username').value,
        password: document.querySelector('#settings-proxy-password').value
      }
    })
    clipboardMonitoring = nextClipboardMonitoring
    ++clipboardGeneration
    clipboardLink = null
    clipboardPreview = null
    renderClipboardBanner()
    if (clipboardMonitoring) clipboardLastText = await readText().catch(() => null)
    document.querySelector('#directory').value = await invoke('default_directory')
    document.querySelector('#douyin-directory').value = await invoke('default_directory')
    showToast('设置已保存')
    document.dispatchEvent(new Event('update-settings-changed'))
  } catch (error) { showToast(String(error), true) }
})
async function installComponent(name) {
  const item = componentStatuses.find(component => component.name === name)
  if (!item || item.installed || installingComponents.has(name)) return
  installingComponents.add(name)
  componentErrors.delete(name)
  renderComponents()
  try {
    await invoke('install_component', { name })
    showToast(`${componentNames[name]}组件已安装`)
  } catch (error) {
    componentErrors.set(name, String(error))
    showToast(`${componentNames[name]}安装失败：${error}`, true)
  } finally {
    installingComponents.delete(name)
    renderComponents()
    await loadComponents()
  }
}
function installSelectedComponent(event) {
  const button = event.target.closest('[data-component]')
  if (button) void installComponent(button.dataset.component)
}
function installAllComponents() {
  const missing = componentStatuses.filter(item => !item.installed && !installingComponents.has(item.name))
  void Promise.allSettled(missing.map(item => installComponent(item.name)))
}
document.querySelector('#component-list').addEventListener('click', installSelectedComponent)
document.querySelector('#component-dialog-list').addEventListener('click', installSelectedComponent)
document.querySelector('#settings-install-all').addEventListener('click', installAllComponents)
document.querySelector('#component-install-all').addEventListener('click', installAllComponents)
document.querySelector('#component-status').addEventListener('click', () => {
  document.querySelector('#component-backdrop').classList.add('open')
  document.querySelector('#component-backdrop').setAttribute('aria-hidden', 'false')
  loadComponents()
})
function closeComponentDialog() {
  document.querySelector('#component-backdrop').classList.remove('open')
  document.querySelector('#component-backdrop').setAttribute('aria-hidden', 'true')
}
document.querySelector('#component-close').addEventListener('click', closeComponentDialog)
document.querySelector('#component-backdrop').addEventListener('click', event => {
  if (event.target === event.currentTarget) closeComponentDialog()
})
async function loadLicenseStatus() {
  try {
    const status = await invoke('license_status')
    licenseActivated = status.activated
    document.querySelector('#license-machine').value = status.machineHash
    document.querySelector('#license-state').textContent = status.activated ? '已永久激活 · 本机机器码未变化' : '未激活或机器码已变化，请输入激活码'
    document.querySelector('#license-status').textContent = status.activated ? '授权：已激活' : '授权：未激活'
    document.querySelector('#license-status').classList.toggle('available', !status.activated)
    document.querySelector('#license-activation-row').hidden = status.activated
  } catch (error) {
    document.querySelector('#license-state').textContent = String(error)
    document.querySelector('#license-status').textContent = '授权状态异常'
  }
}
function openLicenseDialog() {
  const backdrop = document.querySelector('#license-backdrop')
  backdrop.classList.add('open')
  backdrop.setAttribute('aria-hidden', 'false')
  loadLicenseStatus()
}
function closeLicenseDialog() {
  const backdrop = document.querySelector('#license-backdrop')
  backdrop.classList.remove('open')
  backdrop.setAttribute('aria-hidden', 'true')
}
document.querySelector('#license-status').addEventListener('click', openLicenseDialog)
document.querySelector('#license-close').addEventListener('click', closeLicenseDialog)
document.querySelector('#license-backdrop').addEventListener('click', event => {
  if (event.target === event.currentTarget) closeLicenseDialog()
})
document.querySelector('#copy-license-machine').addEventListener('click', async () => {
  try { await writeText(document.querySelector('#license-machine').value); showToast('机器码已复制') }
  catch (error) { showToast(String(error), true) }
})
document.querySelector('#license-activate').addEventListener('click', async () => {
  const button = document.querySelector('#license-activate')
  button.disabled = true
  try {
    await invoke('activate_license', { code: document.querySelector('#license-code').value })
    document.querySelector('#license-code').value = ''
    await loadLicenseStatus()
    showToast('激活成功')
  } catch (error) { showToast(String(error), true) }
  finally { button.disabled = false }
})
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape') return
  if (!editContextMenu.hidden) { hideEditContextMenu(); return }
  if (!jobContextMenu.hidden) { hideJobContextMenu(); return }
  if (document.querySelector('#license-backdrop').classList.contains('open')) { closeLicenseDialog(); return }
  if (document.querySelector('#component-backdrop').classList.contains('open')) { closeComponentDialog(); return }
  if (document.querySelector('#douyin-backdrop').classList.contains('open')) { closeDouyinDialog(); return }
  if (pendingRemoval) closeDeleteDialog()
  else if (dialogOpen) closeDialog()
  else if (detailJobId) closeDetails()
})
document.querySelector('#delete-cancel').addEventListener('click', closeDeleteDialog)
document.querySelector('#delete-backdrop').addEventListener('click', e => {
  if (e.target.id === 'delete-backdrop') closeDeleteDialog()
})
document.querySelector('#delete-form').addEventListener('submit', e => {
  e.preventDefault()
  confirmDelete()
})
document.querySelector('#details-close').addEventListener('click', closeDetails)
document.querySelector('#details-replace-toggle').addEventListener('click', () => {
  const form = document.querySelector('#details-replace-form')
  form.hidden = !form.hidden
  if (!form.hidden) document.querySelector('#details-replace-url').focus()
})
document.querySelector('#details-replace-form').addEventListener('submit', async event => {
  event.preventDefault()
  if (!detailJobId || replacingUrl) return
  replacingUrl = true
  const button = document.querySelector('#details-replace-submit')
  button.disabled = true
  try {
    await invoke('replace_download_url', { id: detailJobId, url: document.querySelector('#details-replace-url').value.trim() })
    document.querySelector('#details-replace-url').value = ''
    document.querySelector('#details-replace-form').hidden = true
    await refresh()
    showToast('新链接已验证，正在续传')
  } catch (error) { showToast(String(error), true) }
  finally { replacingUrl = false; button.disabled = false }
})
document.querySelectorAll('.nav-item[data-filter]').forEach(el => el.addEventListener('click', () => { page = 'tasks'; filter = el.dataset.filter; selectedJobIds.clear(); renderPage() }))
document.querySelectorAll('.nav-item[data-page]').forEach(el => el.addEventListener('click', () => { page = el.dataset.page; selectedJobIds.clear(); renderPage(); if (page === 'settings') loadSettings() }))
document.querySelector('#toolbar-pause').addEventListener('click', () => performSelectedAction('pause'))
document.querySelector('#toolbar-resume').addEventListener('click', () => performSelectedAction('resume'))
document.querySelector('#toolbar-delete').addEventListener('click', () => performSelectedAction('remove'))
document.querySelector('#toolbar-pause-all').addEventListener('click', async () => {
  try {
    const count = await invoke('pause_all_downloads')
    await refresh()
    showToast(count ? `已请求暂停 ${count} 个任务` : '没有正在运行或排队的任务')
  } catch (error) { showToast(String(error), true) }
})
document.querySelector('#toolbar-open').addEventListener('click', async () => {
  const selected = filteredJobs().filter(job => selectedJobIds.has(job.id))
  if (selected.length !== 1) return
  try { await invoke('open_download', { id: selected[0].id }) }
  catch (error) { showToast(String(error), true) }
})
document.querySelector('#toolbar-folder').addEventListener('click', async () => {
  const selected = filteredJobs().filter(job => selectedJobIds.has(job.id))
  if (selected.length !== 1) return
  try { await invoke('open_download_folder', { id: selected[0].id }) }
  catch (error) { showToast(String(error), true) }
})
document.querySelector('#select-all').addEventListener('change', event => {
  for (const job of filteredJobs()) {
    if (event.target.checked) selectedJobIds.add(job.id)
    else selectedJobIds.delete(job.id)
  }
  renderJobs()
})
document.querySelector('#job-list').addEventListener('change', event => {
  const checkbox = event.target.closest('[data-select-id]')
  if (!checkbox) return
  if (checkbox.checked) selectedJobIds.add(checkbox.dataset.selectId)
  else selectedJobIds.delete(checkbox.dataset.selectId)
  renderJobs()
})
document.querySelector('#job-list').addEventListener('click', e => {
  if (e.target.closest('[data-select-id]')) return
  const detail = e.target.closest('[data-detail-id]')
  if (detail) { openDetails(detail.dataset.detailId); return }
  const button = e.target.closest('[data-action]')
  if (button) { performAction(button.dataset.action, button.dataset.id); return }
  const row = e.target.closest('[data-job-id]')
  if (row) { selectedJobIds = new Set([row.dataset.jobId]); renderJobs() }
})
document.querySelector('#job-list').addEventListener('dblclick', e => {
  if (e.target.closest('[data-select-id]')) return
  const row = e.target.closest('[data-job-id]')
  if (row) openDetails(row.dataset.jobId)
})
document.querySelector('#job-list').addEventListener('keydown', e => {
  if (e.key !== 'Enter' && e.key !== ' ') return
  if (e.target.closest('[data-select-id]')) return
  const row = e.target.closest('[data-job-id]')
  if (row) {
    e.preventDefault()
    selectedJobIds = new Set([row.dataset.jobId])
    if (e.key === 'Enter') openDetails(row.dataset.jobId)
    renderJobs()
  }
})

document.querySelector('#download-form').addEventListener('submit', async e => {
  e.preventDefault()
  if (busy) return
  if (!await ensureActivated()) return
  busy = true
  document.querySelector('#submit').disabled = true
  try {
    clearTimeout(previewTimer)
    if (previewKey !== currentPreviewKey()) await runPreview()
    else if (previewPromise) await previewPromise
    const torrent = preview?.kind === 'torrent' || document.querySelector('#download-kind').value === 'torrent' || document.querySelector('#url').value.trim().startsWith('magnet:') || document.querySelector('#url').value.trim().toLowerCase().endsWith('.torrent')
    if (torrent && (!preview || preview.kind !== 'torrent')) throw new Error(previewError || '请先读取 BT 文件列表')
    if (torrent && selectedFiles.size === 0) throw new Error('请至少选择一个文件')
    await invoke('add_download', {
      url: document.querySelector('#url').value,
      kind: document.querySelector('#download-kind').value,
      filename: document.querySelector('#filename').value.trim() || null,
      directory: document.querySelector('#directory').value,
      selectedFiles: torrent && selectedFiles.size < preview.files.length
        ? preview.files.filter((_, index) => selectedFiles.has(index)).map(file => file.name)
        : null,
      torrentRootFolder: torrent ? singleTorrentRoot(preview.files) : null
    })
    if (clipboardLink === document.querySelector('#url').value.trim()) clipboardLink = null
    busy = false
    closeDialog()
    document.querySelector('#download-form').reset()
    ++previewGeneration
    preview = null
    previewKey = ''
    previewError = ''
    selectedFiles = new Set()
    fileQuery = ''
    filePage = 0
    manualName = false
    renderPreview()
    document.querySelector('#directory').value = await invoke('default_directory')
    filter = 'all'
    page = 'tasks'
    renderPage()
    await refresh()
    showToast('下载任务已创建')
  } catch (error) { showToast(String(error), true) }
  finally { busy = false; document.querySelector('#submit').disabled = false }
})

invoke('default_directory').then(dir => { document.querySelector('#directory').value = dir })
invoke('default_directory').then(dir => { document.querySelector('#douyin-directory').value = dir })
renderPage()
loadLicenseStatus()
loadComponents()
refresh()
setInterval(refresh, 750)
invoke('get_settings').then(async settings => {
  clipboardMonitoring = settings.clipboardMonitoring !== false
  if (clipboardMonitoring) clipboardLastText = await readText().catch(() => null)
  else renderClipboardBanner()
}).catch(() => {})
setInterval(checkClipboard, 1000)
startUpdater(showToast)
