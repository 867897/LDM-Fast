<p align="center">
  <img src="src-tauri/icons/icon.png" alt="LDM Fast" width="84">
</p>

<h1 align="center">LDM Fast</h1>

<p align="center"><b>Download Hugging Face model files and videos from YouTube, Bilibili, Douyin, TikTok and X.</b><br>Windows &amp; macOS download manager · Parallel transfers · Resume support · BitTorrent &amp; magnets</p>

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

<p align="center">
  <a href="https://ldmfast.com/en/#download"><img alt="Desktop 0.4.64" src="https://img.shields.io/badge/Desktop-0.4.64-1565c0?style=flat-square"></a>
  <a href="browser-extension/README.en.md"><img alt="Extension 0.3.14" src="https://img.shields.io/badge/Extension-0.3.14-087f74?style=flat-square"></a>
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/License-MITNC--1.0-6441a5?style=flat-square"></a>
</p>

<p align="center">
  <strong><a href="https://ldmfast.com/en/#download">Download for Windows and macOS</a></strong>
  &nbsp; · &nbsp; <a href="https://ldmfast.com/en/#download">Download the extension</a>
  &nbsp; · &nbsp; <a href="#hugging-face">Hugging Face model files</a>
  &nbsp; · &nbsp; <a href="#video-tools">Video tools</a>
  &nbsp; · &nbsp; <a href="docs/usage.en.md">User guide</a>
</p>

![Sample queue showing task progress, speed and status](docs/images/tasks-en.png)

## Install and activate

1. Choose the **Windows portable EXE** or **macOS DMG** on the official site. Run the EXE directly or drag the Mac app into Applications.
2. Click **License: inactive** on the bottom bar and enter your activation code. First activation sends the code and a device ID hash to the official licensing service. Source builds use the same service.

Switch between English and Chinese in the sidebar. The app downloads additional components on demand for torrents and videos and checks their SHA-256 hashes before installation.

## Hugging Face

To download weights or a quantized model, open **Files and versions** in a public model repository. Right-click the download icon next to a `.safetensors`, `.gguf` or `config.json` file and copy the link. Here is a 1.50 GB example from [Qwen3-0.6B](https://huggingface.co/Qwen/Qwen3-0.6B/tree/main).

```text
https://huggingface.co/Qwen/Qwen3-0.6B/resolve/main/model.safetensors
```

1. Click **Add download**, paste the URL and select **Regular file**.
2. Check the filename `model.safetensors` and the destination, then click **Start download**.
3. For sharded weights, add each required shard and its index separately. Keep the original filenames together in one folder. For GGUF, choose the quantization you need.

**Resuming large files.** Keep the original `/resolve/` link. Parallel downloads and resuming depend on byte ranges and a strong ETag or Last-Modified value. [Shards, expired links and resuming](docs/usage.en.md#hugging-face)

## Video tools

![Tools showing the Douyin, TikTok, YouTube and X video options](docs/images/tools-en.png)

Open **Tools** in the sidebar and choose a site. Paste a link, click **Parse video**, choose an available quality, check the filename and folder, then click **Add to downloads**. Open **Parse history** to pick a different quality later.

| Site | What to paste | How it works |
| --- | --- | --- |
| Douyin and TikTok | A share link, text containing a link, or a Douyin video ID | The tools use streams that the site provides without a platform watermark. Text and logos embedded in the frames remain visible. |
| YouTube | A video URL or short share link | Choose from the available resolutions. FFmpeg merges separate video and audio tracks. |
| X / Twitter | The URL of a post containing video | Paste the individual post URL to identify its video and select a quality. |
| Bilibili | A video page or `b23.tv` short link | Paste it into **Add download** or use the [browser extension](browser-extension/README.en.md) to detect qualities on the page. |

### Other downloads

- **HTTP and HTTPS** · Paste a direct URL. Set the connection count, queue concurrency and per-task speed limit in Settings.
- **BitTorrent** · Paste a magnet link or torrent URL, or import a local `.torrent` file. Search the folder tree and select the files you want.
- **HLS and DASH** · In **Add download**, paste a `.m3u8` or `.mpd` URL and choose **Video / HLS / DASH**. Qualities depend on the source. DRM is unsupported.

<table>
<tr>
<td width="34%" align="center"><img src="docs/images/extension-en.png" width="310" alt="Extension quality selector"></td>
<td valign="middle">

<h3>Send a video from your browser</h3>

1. Open **Settings → Browser video detection** in the app and copy the pairing code.
2. Paste it into the extension’s **Settings** and save.
3. On a supported page, click **Detect current video**, choose a quality and select **Add to LDM Fast**.

[Installation and pairing](browser-extension/README.en.md) · [Permissions and privacy](browser-extension/STORE-SUBMISSION.en.md)

</td>
</tr>
</table>

The extension works in Chrome, Edge and other Chromium browsers. When you detect or add a video, it may send the supported site’s cookies to the app on your computer. Screenshots show sample tasks and video metadata.

## Build from source

On Windows, install Node.js 24, npm, stable Rust (MSVC), Visual Studio C++ Build Tools and WebView2. Run the following in the repository root. [macOS build and test guide](MAC-TEST.en.md)

```sh
npm ci
npm run build
npm run tauri build -- --no-bundle
```

The final command embeds the frontend in the portable EXE. Run `python tools/prepare-release.py` to package the extension as `release/LDM-Fast-Extension.zip`. [Build requirements and test fixtures](docs/usage.en.md#development)

## License

Copyright © 2026 867897. Original work in this repository is available under [MIT + NO CLAUDE (MITNC-1.0)](LICENSE). Section 2 excludes Anthropic and the parties and systems defined there. This is a source-available license. Third-party code, binaries and icons retain their own terms. [QuickJS-NG license](third_party/quickjs-ng-LICENSE.txt) · [License template](https://github.com/the-shop/mitnc/blob/v1.1/versions/MITNC-1.0/LICENSE)

## Acknowledgments

Thanks to the maintainers and contributors of these open-source projects.

- [Tauri](https://tauri.app/), [Rust](https://www.rust-lang.org/), [Tokio](https://tokio.rs/), [reqwest](https://github.com/seanmonstar/reqwest) and [Vite](https://vite.dev/) power the desktop window, network transfers and frontend build.
- [rqbit](https://github.com/ikatson/rqbit) handles torrent metadata, peers and selective downloads.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [QuickJS-NG](https://github.com/quickjs-ng/quickjs) handle video extraction and JavaScript. The Douyin plugin credits [this upstream contribution](https://github.com/yt-dlp/yt-dlp/pull/17826).
- [FFmpeg](https://ffmpeg.org/) merges and converts media. Thanks to the [Windows](https://github.com/yt-dlp/FFmpeg-Builds) and [macOS](https://github.com/binmgr/ffmpeg) build maintainers.
