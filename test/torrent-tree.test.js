import test from 'node:test'
import assert from 'node:assert/strict'
import { buildTorrentTree, defaultTorrentSelection, singleTorrentRoot } from '../src/torrent-tree.js'

test('video torrent shows folders and leaves padding unselected', () => {
  const files = [
    { name: 'BST-025\\BST-025.jpg', size: 10 },
    { name: 'BST-025\\BST-025.mp4', size: 100 },
    { name: '_____padding_file_0_如果您看到此文件', size: 5 },
    { name: 'EVO-003\\EVO-003-cd1.mp4', size: 200 }
  ]
  assert.deepEqual([...defaultTorrentSelection(files)], [1, 3])
  assert.equal(singleTorrentRoot(files), null)
  const tree = buildTorrentTree(files, 'EVO 働くオンナ')
  assert.deepEqual([...tree.root.folders.keys()], ['BST-025', 'EVO-003'])
  assert.equal(tree.root.files[0].name, '_____padding_file_0_如果您看到此文件')
})

test('one real root is shown once and can be renamed as the save folder', () => {
  const files = [{ name: 'source/a.bin', size: 1 }, { name: 'source/sub/b.bin', size: 2 }, { name: '_____padding_file_0', size: 3 }]
  assert.equal(singleTorrentRoot(files), 'source')
  const tree = buildTorrentTree(files, 'source')
  assert.equal(tree.root.files[0].name, 'a.bin')
  assert.deepEqual([...tree.root.folders.keys()], ['sub'])
})
