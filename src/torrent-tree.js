const videoExtensions = new Set(['mp4', 'mkv', 'mov', 'avi', 'webm', 'flv', 'wmv', 'm4v', 'ts', 'm2ts'])

export function isVideoFile(name) {
  return videoExtensions.has(String(name).split('.').pop().toLowerCase())
}

export function isPaddingFile(name) {
  const path = String(name).replaceAll('\\', '/').toLowerCase()
  return path.split('/').some(part => part === '.pad' || part.startsWith('_____padding_file_'))
}

export function defaultTorrentSelection(files) {
  const available = files.map((file, index) => ({ file, index })).filter(({ file }) => !isPaddingFile(file.name))
  const videos = available.filter(({ file }) => isVideoFile(file.name))
  return new Set((videos.length ? videos : available).map(({ index }) => index))
}

export function singleTorrentRoot(files) {
  const content = files.filter(file => !isPaddingFile(file.name))
  if (!content.length) return null
  let root = null
  for (const file of content) {
    const parts = String(file.name).replaceAll('\\', '/').split('/').filter(Boolean)
    if (parts.length < 2) return null
    if (root === null) root = parts[0]
    else if (root !== parts[0]) return null
  }
  return root && root !== '.' && root !== '..' ? root : null
}

export function buildTorrentTree(files, originalName) {
  const rootFolder = singleTorrentRoot(files)
  const stripRoot = rootFolder && rootFolder === originalName
  const nodes = []
  const makeFolder = (name, depth) => {
    const node = { id: nodes.length, name, depth, folders: new Map(), files: [], indices: [] }
    nodes.push(node)
    return node
  }
  const root = makeFolder(originalName || 'BT 内容', 0)
  files.forEach((file, index) => {
    let parts = String(file.name).replaceAll('\\', '/').split('/').filter(Boolean)
    if (stripRoot) parts = parts.slice(1)
    if (!parts.length) parts = [file.name]
    let node = root
    node.indices.push(index)
    for (const name of parts.slice(0, -1)) {
      if (!node.folders.has(name)) node.folders.set(name, makeFolder(name, node.depth + 1))
      node = node.folders.get(name)
      node.indices.push(index)
    }
    node.files.push({ index, name: parts.at(-1) })
  })
  return { root, nodes, rootFolder }
}
