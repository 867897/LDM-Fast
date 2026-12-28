// The Chinese UI remains the source text. Keep its original value so switching
// languages also works for status messages and dialogs created after startup.
const english = {
  '下载任务': 'Downloads', '所有下载': 'All downloads', '正在下载': 'Downloading', '已完成': 'Completed',
  '文件分类': 'File types', '视频': 'Video', '文档': 'Documents', '音乐': 'Music',
  '压缩包': 'Archives', '程序': 'Programs', '其他': 'Other', '小工具': 'Tools',
  '设置': 'Settings', '关于': 'About', '管理下载任务与文件。': 'Manage downloads and files.',
  '就绪': 'Ready', '刷新': 'Refresh', '↻ 刷新': '↻ Refresh', '添加下载': 'Add download',
  '撤销': 'Undo', '重做': 'Redo', '剪切': 'Cut', '复制': 'Copy', '粘贴': 'Paste', '全选': 'Select all',
  '继续下载': 'Resume', '暂停下载': 'Pause', '全部暂停': 'Pause all', '删除': 'Delete',
  '打开': 'Open', '打开文件夹': 'Open folder', '名称': 'Name', '大小': 'Size',
  '状态': 'Status', '进度': 'Progress', '下载速度': 'Speed', '详情': 'Details',
  '若解析失败，可安装浏览器扩展，在视频网页解析后发送到本程序下载。': 'If parsing fails, use the browser extension to send videos to this app.',
  '点击工具打开操作窗口。': 'Choose a tool to open it.', '抖音去水印': 'Douyin video',
  '口令、分享链接 · 清晰度选择': 'Share text or link · Choose quality',
  'TikTok 去水印': 'TikTok video', '分享链接 · 清晰度选择': 'Share link · Choose quality',
  'YouTube 视频': 'YouTube video', 'X 视频': 'X video', '帖子链接 · 清晰度选择': 'Post link · Choose quality',
  '保存位置、下载任务与网络代理。': 'Save location, downloads, and proxy.',
  '保存位置与剪贴板': 'Save location and clipboard', '全局下载位置': 'Default download folder',
  '新任务默认保存到此处，添加下载时可单独修改。': 'New downloads are saved here by default. You can change it for each download.',
  '浏览': 'Browse', '剪贴板监测': 'Clipboard monitoring', '复制下载链接时显示提示': 'Show a prompt when you copy a download link',
  '下载连接数（1–64）': 'Connections (1–64)', '自动线程': 'Automatic connections',
  '同时运行任务数': 'Concurrent downloads', '单任务限速（KiB/s）': 'Speed limit per download (KiB/s)',
  '默认固定 8 连接；自动线程从 8 起步，最多 64。0 KiB/s 为不限速。连接数和限速对新任务生效，同时运行任务数立即影响队列。': 'Default: 8 connections. Automatic mode starts at 8 and uses up to 64. Set 0 KiB/s for no limit. Connection and speed settings apply to new downloads; concurrency affects the queue immediately.',
  '网络代理': 'Network proxy', '启用代理': 'Enable proxy', '关闭时使用电脑当前网络': 'Use the current network when disabled',
  '类型': 'Type', '代理地址': 'Proxy host', '端口': 'Port', '用户名（可选）': 'Username (optional)', '密码（可选）': 'Password (optional)',
  '适用于普通文件、视频、组件和更新下载。BT 下载由独立引擎处理，不使用此代理。': 'Applies to files, videos, components, and updates. BT uses a separate engine and does not use this proxy.',
  '浏览器视频识别': 'Browser video detection',
  'Chrome / Edge 加载浏览器扩展后，复制配对码到扩展。扩展只读取当前视频网站的 Cookie，用于本机预览和下载。': 'Load the browser extension in Chrome or Edge, then copy the pairing code into it. The extension reads cookies from the current video site only for local preview and download.',
  '下载扩展': 'Download extension', '复制配对码': 'Copy pairing code', '下载环境组件': 'Download components',
  '组件从 GitHub 下载，安装前校验 SHA-256。': 'Components are downloaded from GitHub and verified with SHA-256 before installation.',
  '一键安装': 'Install all', '保存设置': 'Save settings', '关于 LDM Fast': 'About LDM Fast',
  '一个轻量的下载管理器。': 'A lightweight download manager.', '支持方式': 'Supported downloads',
  '普通 HTTP/HTTPS 文件、BT / 磁力链、视频链接': 'HTTP/HTTPS files, BT / magnet links, and video links',
  '下载引擎': 'Download engines',
  '普通文件使用内置引擎；BT 使用 rqbit；视频解析使用 yt-dlp，部分合并需要 FFmpeg。': 'Files use the built-in engine; BT uses rqbit; videos use yt-dlp, with FFmpeg for some merges.',
  '更新提示': 'Update checks', '启动时检查 Mac 新版本，可选择国内或国外地址下载 DMG 安装。': 'Check for new Mac versions at startup. Download the DMG from a China or global link.',
  '启动时在后台检查，右下角显示可用的新版本。': 'Check in the background at startup and show available updates at the bottom right.',
  '第三方许可': 'Third-party licenses', '未选择任务': 'No task selected',
  '组件检测中': 'Checking components', '授权状态检测中': 'Checking license',
  '发现新版本': 'New version available', '准备中…': 'Preparing…', '取消': 'Cancel',
  '国外下载': 'Global download', '国内下载': 'China download', '立即更新': 'Update now', '关闭': 'Close',
  '授权状态': 'License status', '正在读取机器码…': 'Reading device ID…',
  '复制机器码': 'Copy device ID', '激活': 'Activate', '解析公开作品并选择清晰度': 'Parse a public video and choose quality',
  '解析视频': 'Parse video', '解析历史': 'Parse history', '抖音口令或分享链接': 'Douyin share text or link',
  '清晰度': 'Quality', '保存文件名': 'File name', '保存位置': 'Save location',
  '只使用解析到的无平台水印播放源；画面里原有的文字或标记不会被抹除。': 'Uses the source without a platform watermark. Existing text or marks in the video remain.',
  '加入下载任务': 'Add to downloads', '清空历史': 'Clear history',
  '确定清空全部解析历史？已建立的下载任务不受影响。': 'Clear all parse history? Existing downloads will remain.',
  '确定清空': 'Clear all', '确认删除任务？': 'Delete task?', '同时删除本地文件': 'Also delete local files',
  '下载详情': 'Download details', '创建时间': 'Created', '完成时间': 'Completed',
  '失败原因': 'Failure reason', '来源链接': 'Source link', '更换链接继续': 'Resume with a new link',
  '同一文件的新下载链接': 'New link for the same file',
  '将核对文件大小和版本标识，匹配后保留已下载的数据继续。': 'The file size and version will be checked before resuming with existing data.',
  '验证并继续': 'Verify and resume', '打开文件位置': 'Open file location', '属性': 'Properties',
  '下载链接或种子路径': 'Download link or torrent path', 'BT/磁链无法保证下载速度！！': 'BT/magnet download speed is not guaranteed!',
  '导入 .torrent': 'Import .torrent', '下载模式': 'Download mode', '自动识别': 'Auto-detect',
  '普通文件': 'Regular file', 'BT / 磁力链': 'BT / magnet link', '视频 / HLS / DASH': 'Video / HLS / DASH',
  '自动获取后仍可修改': 'You can change it after auto-detection', '保存目录': 'Save folder', '开始下载': 'Start download',
  '系统下载文件夹': 'System Downloads folder', '浏览器扩展配对码': 'Browser extension pairing code',
  '全选当前列表': 'Select all visible tasks', '未知': 'Unknown', '未记录': 'Not recorded',
  '下载中': 'Downloading', '正在暂停': 'Pausing', '已暂停': 'Paused', '排队中': 'Queued', '失败': 'Failed',
  '视频解析': 'Video parsing', '视频合并': 'Video merging', '还没有下载任务': 'No downloads yet',
  '这里还没有任务': 'No tasks here yet', '点击上方“添加下载”开始下载。': 'Click “Add download” above to get started.',
  '任务状态或文件类型符合时会显示在这里。': 'Tasks matching this status or file type will appear here.',
  '未知大小': 'Unknown size', '查看下载详情': 'View download details',
  '下载链接已过期，请在详情中更换同一文件的新链接': 'This link expired. Open details to replace it with a new link for the same file.',
  '请先暂停勾选的运行中任务': 'Pause the selected running tasks first.',
  '暂停': 'Pause', '继续': 'Resume', '读取任务失败': 'Could not load tasks',
  '请先激活 LDM Fast': 'Activate LDM Fast first', '取消全选': 'Deselect all', '全选': 'Select all',
  '没有匹配的文件': 'No matching files', '保存文件夹名': 'Folder name',
  '文件夹内保留种子目录结构': 'Keep the torrent folder structure',
  '正在读取文件信息…磁力链需要先从 Peer 获取文件列表。': 'Reading file information… Magnet links need to get the file list from peers.',
  '重试': 'Retry', '搜索种子内的文件': 'Search files in the torrent', '搜索种子文件': 'Search torrent files',
  '上一页': 'Previous', '下一页': 'Next', '已获取文件名，可以在上方修改。': 'File name loaded. You can change it above.',
  'BT 种子文件': 'BT torrent file', '本机接入服务已启动': 'Local bridge is running',
  '本机接入服务尚未启动，请重开软件': 'Local bridge is not running. Restart the app.',
  '配对码已复制': 'Pairing code copied', '组件正常': 'Components ready', '组件有更新': 'Component updates available',
  '未安装': 'Not installed', '已就绪': 'Ready', '安装中': 'Installing', '更新': 'Update', '安装': 'Install',
  '安装中…': 'Installing…', '安装失败 · 点击重试': 'Install failed · Click to retry',
  '组件未安装': 'Components missing', '安装剩余组件': 'Install missing components',
  '还没有解析历史。解析成功后会自动保存在这里。': 'No parse history yet. Successful results will appear here.',
  '作者未提供': 'Unknown creator', '已从解析历史选中，可直接下载': 'Selected from parse history. Ready to download.',
  '未提供分辨率 · 自动选择': 'No resolution · Choose automatically',
  '来源未提供分辨率信息': 'No resolution information from source',
  'TikTok 分享链接或分享文案': 'TikTok share link or text',
  'YouTube 分享链接或视频链接': 'YouTube share link or video URL',
  'X 帖子链接或分享文案': 'X post link or shared text',
  '仅解析公开视频；部分视频可能需要登录或受地区限制。': 'Only public videos are supported. Some may require sign-in or have region restrictions.',
  '仅解析公开视频；部分帖子可能需要登录或受地区限制。': 'Only public posts are supported. Some may require sign-in or have region restrictions.',
  '正在读取视频与清晰度…': 'Loading video and quality options…',
  '清晰度已不可用': 'Quality option is unavailable', '解析历史已清空': 'Parse history cleared',
  '下载连接数请输入 1 到 64 的整数': 'Enter an integer from 1 to 64 for connections.',
  '代理端口请输入 1 到 65535 的整数': 'Enter an integer from 1 to 65535 for the proxy port.',
  '设置已保存': 'Settings saved', '已永久激活 · 本机机器码未变化': 'Permanently activated · Device ID unchanged',
  '未激活或机器码已变化，请输入激活码': 'Not activated or device ID changed. Enter an activation code.',
  '授权：已激活': 'License: active', '授权：未激活': 'License: inactive', '授权状态异常': 'License status error',
  '机器码已复制': 'Device ID copied', '激活成功': 'Activation successful',
  '新链接已验证，正在续传': 'New link verified. Resuming download.',
  '没有正在运行或排队的任务': 'No running or queued tasks', '请先读取 BT 文件列表': 'Load the BT file list first',
  '请至少选择一个文件': 'Select at least one file', '下载任务已创建': 'Download created',
  '检查更新失败 · 点击重试': 'Update check failed · Click to retry',
  '当前没有可用更新': 'No update available', '点击下载': 'Click to download', '点击安装': 'Click to install',
  '安装包待发布': 'Installer pending', '正在准备更新…': 'Preparing update…',
  '已在浏览器打开 Mac 下载地址': 'Opened the Mac download link in your browser',
  '添加下载链接或种子': 'Add a download link or torrent',
  '继续所选任务': 'Resume selected tasks', '暂停所选任务': 'Pause selected tasks',
  '暂停全部运行和排队任务': 'Pause all running and queued tasks',
  '删除所选任务': 'Delete selected tasks', '打开所选已完成文件': 'Open selected completed file',
  '打开所选任务的保存文件夹': 'Open the selected task folder',
  '机器码': 'Device ID', '输入永久激活码': 'Enter permanent activation code',
  '粘贴整段分享文案，例如：复制打开抖音… https://v.douyin.com/…/': 'Paste the full shared text, for example: https://v.douyin.com/…/',
  '关闭详情': 'Close details', '粘贴新的 HTTP/HTTPS 下载链接': 'Paste a new HTTP/HTTPS download link',
  '读取链接后自动填入；也可手动填写': 'Filled from the link automatically; you can also edit it',
  '安装失败': 'Installation failed', '读取组件状态失败': 'Could not read component status',
  '选择目录失败': 'Could not choose folder', '读取解析历史失败': 'Could not load parse history',
  '删除解析历史失败': 'Could not delete parse history', '清空解析历史失败': 'Could not clear parse history',
  '读取激活状态失败': 'Could not load activation status', '复制配对码失败': 'Could not copy pairing code',
  '导入种子失败': 'Could not import torrent', '无法监听更新进度': 'Could not track update progress',
  '下载源大小；转码后以最终文件为准': 'Source size; final size may change after conversion',
  '解析中': 'Parsing', '连接中': 'Connecting', '合并中': 'Merging',
  '准备引擎': 'Preparing engine', '保存中': 'Saving', '正在下载更新…': 'Downloading update…',
  '下载安装新的 DMG': 'Download and install the new DMG',
  '选择': 'Select', '清晰度未知': 'Unknown quality',
  '粘贴 TikTok 分享链接，例如：https://vt.tiktok.com/…/': 'Paste a TikTok share link, for example: https://vt.tiktok.com/…/',
  '粘贴 YouTube 视频链接，例如：https://www.youtube.com/watch?v=WqsgEsKzm00': 'Paste a YouTube video link, for example: https://www.youtube.com/watch?v=WqsgEsKzm00',
  '粘贴 X 帖子链接，例如：https://x.com/halfxai/status/2136105369546207293': 'Paste an X post link, for example: https://x.com/halfxai/status/2136105369546207293'
}

const patterns = [
  [/^(\d+) 个任务$/, n => `${n} tasks`],
  [/^共 (\d+) 个任务$/, n => `${n} tasks total`],
  [/^(\d+) 条历史$/, n => `${n} history items`],
  [/^(\d+) 个（默认）$/, n => `${n} (default)`],
  [/^(\d+) 个$/, n => `${n}`],
  [/^查看(.+)的任务。$/, name => `View ${translateChinese(name).toLowerCase()} tasks.`],
  [/^已选 (\d+) 个任务$/, n => `${n} tasks selected`],
  [/^已选：(.*)$/, name => `Selected: ${name}`],
  [/^选择 (.+)$/, name => `Select ${name}`],
  [/^确认删除 (\d+) 个任务？$/, n => `Delete ${n} tasks?`],
  [/^已下载 (.+)$/, amount => `Downloaded ${amount}`],
  [/^源 (.+)$/, amount => `Source ${amount}`],
  [/^已选 (\d+) \/ (\d+) 个文件 · (.+)$/, (a, b, size) => `${a} / ${b} files selected · ${size}`],
  [/^(\d+) \/ (\d+) 页 · (\d+) 个文件$/, (a, b, n) => `Page ${a} / ${b} · ${n} files`],
  [/^种子文件 (\d+) 个 · (.+)$/, (n, size) => `${n} torrent files · ${size}`],
  [/^组件安装中 (\d+)$/, n => `${n} components installing`],
  [/^组件有更新 (\d+)$/, n => `${n} component updates`],
  [/^组件未安装 (\d+)$/, n => `${n} components missing`],
  [/^(.+) 高$/, height => `${height} high`],
  [/^版本 (.+) · 开发：(.+)$/, (version, author) => `Version ${version} · By ${author}`],
  [/^解析完成，找到 (\d+) 档清晰度$/, n => `Parsed successfully · ${n} quality options`],
  [/^已(暂停|继续|删除) (\d+) 个任务(，(\d+) 个失败：(.+))?$/, (action, count, _failure, failed, error) => `${{ 暂停: 'Paused', 继续: 'Resumed', 删除: 'Deleted' }[action]} ${count} tasks${failed ? `; ${failed} failed: ${error}` : ''}`],
  [/^已删除 (\d+) 个任务(及其本地文件|，本地文件已保留)(，(\d+) 个失败：(.+))?$/, (count, local, _failure, failed, error) => `Deleted ${count} tasks${local === '及其本地文件' ? ' and local files' : '; local files kept'}${failed ? `; ${failed} failed: ${error}` : ''}`],
  [/^(.+)组件已安装$/, component => `${component} installed`],
  [/^(.+)安装失败：(.+)$/, (component, error) => `${translateChinese(component)} installation failed: ${error}`],
  [/^(.+)视频已加入下载任务$/, site => `${site} video added to downloads`],
  [/^发现更新 v(.+) · (.+)$/, (version, action) => `Update v${version} · ${translateChinese(action)}`],
  [/^可更新至 v([^（。]+)(?:（(.+)）)?(。.*)?$/, (version, note, releaseNotes) => `Update available: v${version}${note ? ` (${translateChinese(note)})` : ''}${releaseNotes || ''}`],
  [/^(.+)：(.+)$/, (label, detail) => english[label] ? `${english[label]}: ${detail}` : null]
]

export function translateChinese(value) {
  if (english[value]) return english[value]
  for (const [pattern, replace] of patterns) {
    const match = value.match(pattern)
    if (match) {
      const result = replace(...match.slice(1))
      if (result != null) return result
    }
  }
  return value
}

export function initLanguage(root = document.querySelector('#app')) {
  const textStates = new WeakMap()
  const attributeStates = new WeakMap()
  const switchButton = root.querySelector('#language-switch')
  const switchLabel = root.querySelector('#language-switch-label')
  switchButton.dataset.noTranslate = ''
  let language = localStorage.getItem('ldm-language') === 'en' ? 'en' : 'zh'

  function localize(value) {
    const match = value.match(/^(\s*)([\s\S]*?)(\s*)$/)
    return match[1] + translateChinese(match[2]) + match[3]
  }

  function updateText(node) {
    if (!node.nodeValue.trim() || node.parentElement?.closest('[data-no-translate], .file-name, #douyin-title, .tool-history-item-info strong, script, style, code, pre')) return
    const previous = textStates.get(node)
    const original = previous && node.nodeValue === previous.rendered ? previous.original : node.nodeValue
    const rendered = language === 'en' ? localize(original) : original
    textStates.set(node, { original, rendered })
    if (node.nodeValue !== rendered) node.nodeValue = rendered
  }

  function updateAttribute(element, name) {
    if (element.closest('[data-no-translate], .file-name, .tool-history-item-info strong')) return
    const value = element.getAttribute(name)
    if (value == null) return
    let states = attributeStates.get(element)
    if (!states) { states = {}; attributeStates.set(element, states) }
    const previous = states[name]
    const original = previous && value === previous.rendered ? previous.original : value
    const rendered = language === 'en' ? localize(original) : original
    states[name] = { original, rendered }
    if (value !== rendered) element.setAttribute(name, rendered)
  }

  function visit(node) {
    if (node.nodeType === Node.TEXT_NODE) { updateText(node); return }
    if (node.nodeType !== Node.ELEMENT_NODE || node.closest('[data-no-translate]')) return
    for (const element of [node, ...node.querySelectorAll('*')]) {
      for (const name of ['placeholder', 'title', 'aria-label']) if (element.hasAttribute(name)) updateAttribute(element, name)
    }
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    while (walker.nextNode()) updateText(walker.currentNode)
  }

  function refresh() {
    document.documentElement.lang = language === 'en' ? 'en' : 'zh-CN'
    switchLabel.textContent = language === 'en' ? 'Language · 中文' : '语言 · EN'
    switchButton.title = language === 'en' ? '切换到中文' : 'Switch to English'
    visit(root)
  }

  switchButton.addEventListener('click', () => {
    language = language === 'zh' ? 'en' : 'zh'
    localStorage.setItem('ldm-language', language)
    refresh()
  })
  refresh()
  new MutationObserver(mutations => {
    for (const mutation of mutations) {
      if (mutation.type === 'characterData') updateText(mutation.target)
      else if (mutation.type === 'attributes') updateAttribute(mutation.target, mutation.attributeName)
      else for (const node of mutation.addedNodes) visit(node)
    }
  }).observe(root, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['placeholder', 'title', 'aria-label'] })
}
