[简体中文](usage.md)

# LDM Fast user guide

[Project home](../README.en.md) · [Official downloads](https://ldmfast.com/en/#download) · [Browser extension](../browser-extension/README.en.md)

## Startup and local files

Run `LDM-Fast-0.4.64.exe` directly on Windows. You need WebView2. The app downloads components for torrents and videos on first use and verifies SHA-256 before installing them. The first video setup can add about 117 MB. QuickJS-NG is bundled on Windows for YouTube JavaScript processing.

Windows caches engines in `%LOCALAPPDATA%\LSRDownload\engines`. The task list lives at `%LOCALAPPDATA%\LSRDownload\jobs.json`, with `settings.json` in the same folder. On startup the app imports data from older locations when present. Close the previous copy before switching builds.

## Choosing a download mode

| Mode | Input | What happens |
| --- | --- | --- |
| File | Direct HTTP or HTTPS URL | Parallel transfers and safe resume require byte ranges and either a strong ETag or a Last-Modified value. Otherwise a single connection is used and resuming may restart the transfer. |
| BitTorrent | Magnet link, torrent URL or absolute path to a local `.torrent` | Select files before starting. Resuming verifies existing pieces. Seeding stops at completion. |
| Video | A video page, HLS `.m3u8` or DASH `.mpd` | yt-dlp retrieves the media and FFmpeg merges streams. Each task fetches one video by default. DRM is unsupported. |

**Auto-detect** recognizes magnets, torrent links, HLS, DASH and common video sites. For other pages, choose **Video** manually. Direct links use the filename supplied by the server when available. Torrents use the torrent name. Edit either before you start. On Windows, the initial destination is the Downloads folder. Settings lets you change the default folder.

**Connections and speed.** File transfers start with eight connections. Pick 1–64 or enable automatic adjustment, which starts at eight and can grow to 64. Servers without range support use a single connection. Video mode uses the configured number of concurrent fragments, or eight in automatic mode. rqbit manages its own peers. Connection settings and per-task speed limits apply to new tasks. Set the KiB/s limit to zero for unlimited speed. Up to eight tasks can run at once, with three by default. Changes to this limit affect the waiting queue.

**Torrents.** Import a local file in the new download dialog. Search the file tree and select files across pages. The list appears once the client fetches the magnet link’s metadata. A torrent with few peers may time out. Progress counts verified data.

**Clipboard.** While the app is running, copying one HTTP link, magnet link or torrent path can bring up a new download prompt. Click the prompt to fill in the link and confirm to start. Turn off clipboard monitoring in Settings to disable this feature.

## Hugging Face

In the [Qwen3-0.6B file list](https://huggingface.co/Qwen/Qwen3-0.6B/tree/main), use the download icon beside `model.safetensors`. Check the path to see what you copied.

| Path | What you get |
| --- | --- |
| `/tree/main/` | A directory listing for browsing the repository. |
| `/blob/main/model.safetensors` | A file information page. Saving this URL can give you HTML. |
| `/resolve/main/model.safetensors` | A link to the weights. Paste this in **Add download → Regular file**. |

**Shards.** If the repository has `model.safetensors.index.json`, look at `weight_map` and add each distinct shard filename once. Keep the index and shards in their original folder structure. Your loader may also need `config.json` and tokenizer files. Each task downloads one file. The app does not sync a whole repository.

**Resuming.** To keep all shards on the same revision while `main` changes, select a specific commit in the file browser before copying links. For a paused or failed task with an expired URL, open **Details → Resume with a new link**. Paste a fresh URL for the same revision and shard and click **Verify and resume**. The app checks the file size and available version metadata. Keep partial files until verification succeeds.

**Access.** Use a public link that works without signing in. If you get HTTP 401 or 403, check access to the file first. The browser extension handles video sites and does not pass Hugging Face credentials to file downloads.

## Browser and video

The [extension](../browser-extension/README.en.md) reads available qualities and sends the chosen task to the desktop app. The app can retain task cookies until completion or deletion. Site changes, account entitlements and region affect available streams.

- Bilibili prefers H.264. Other codecs may be converted to H.264/AAC MP4 for playback compatibility.
- The bundled Douyin plugin initializes a session for Douyin links and prefers H.264. HEVC-only streams are converted to H.264/AAC MP4. It skips sources marked as watermarked and reports an error when only those sources are available. Marks embedded in the frames remain visible.
- Douyin links with `modal_id` resolve to a single video. The extension can identify the visible player in a feed. Use the video’s share link if playback has not started.

The desktop app bundles a Douyin extractor plugin. It runs only for Douyin links and initializes the session and request signature for the video details API. Windows writes the plugin to `%LOCALAPPDATA%\LSRDownload\yt-dlp-plugins` on first use. Public links may work directly. Use the extension to provide site cookies for content that needs a login.

## Tasks and files

Filter by status or file type in the sidebar. Right-click a row to open the file, show it in its folder or change the task state. Drag a column boundary to resize adjacent columns. Width ratios are saved locally. Double-click it to see the source, dates, byte counts and progress grid. Unknown sizes show downloaded bytes and an animated grid until the total becomes available. After that, 400 cells represent measured progress.

- Direct downloads use a `.part` file until validation passes. Video and BT tasks use separate temporary directories. The app moves completed video files and renames completed torrent directories.
- Pausing keeps partial files. Deleting a task removes its record by default. Confirm the local file option to remove completed files and partial data too.
- After an unexpected exit, active tasks return paused and queued tasks stay queued.
- On Windows, closing the window hides it in the tray. Click the tray icon or start the app again to restore it. Right-click the tray icon and choose **Exit** to quit.
- Windows checks for updates at startup and every minute. Pause running and queued tasks before updating. After confirmation the app downloads the new EXE to `%LOCALAPPDATA%\LSRDownload\update-staging`, verifies SHA-256, replaces the executable and restarts.
- The app does not support FTP/SFTP, ed2k, manual cookie entry, sustained torrent seeding or subdividing active ranges.

Use the toolbar to add, resume, pause or remove tasks, pause the whole queue, open a file or reveal its folder. Opening a file requires a completed task. Settings includes the destination, clipboard monitoring, queue limits and components. Clipboard monitoring starts enabled. About shows the app and engine versions. The video watermark tool is a placeholder.

## Development

For Windows, install Node.js, npm, Rust MSVC, Visual Studio C++ Build Tools and WebView2. The EXE embeds `tools/qjs.exe`. Run these commands from the repository root. For macOS, follow the [Mac build guide](../MAC-TEST.en.md).

```sh
npm ci
npm run build
node --test "test/*.test.js" "test-fixtures/*.test.*js"
npm run tauri build -- --no-bundle
```

For offline integration tests, place `rqbit.exe`, `yt-dlp.exe` and `ffmpeg-pinned.zip` in `tools/`. Copy the EXE and DLL files from the archive’s `bin/` directory into that folder. Check the versions and SHA-256 values against the [Windows engine definitions](../src-tauri/src/engine_install.rs), then run `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib`. Production builds fetch components on demand. [Mac engine definitions](../src-tauri/src/engine_install_macos.rs)

Windows reads the version, download URLs, size and SHA-256 from `/api/update/windows` on the official site. Mac uses `/api/version/macos` and opens the DMG URL in a browser. The website and activation service are deployed separately.
