<p align="center">
  <img src="src-tauri/icons/icon.png" alt="LDM Fast" width="84">
</p>

<h1 align="center">LDM Fast</h1>

<p align="center"><b>One download queue for files, torrents and videos on Windows and macOS.</b></p>

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

<p align="center">
  <a href="https://ldmfast.com/en/#download"><img alt="Desktop 0.4.64" src="https://img.shields.io/badge/Desktop-0.4.64-1565c0?style=flat-square"></a>
  <a href="browser-extension/README.en.md"><img alt="Extension 0.3.14" src="https://img.shields.io/badge/Extension-0.3.14-087f74?style=flat-square"></a>
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/License-MITNC--1.0-6441a5?style=flat-square"></a>
</p>

<p align="center">
  <strong><a href="https://ldmfast.com/en/#download">Download for Windows and macOS</a></strong>
  &nbsp; · &nbsp; <a href="https://ldmfast.com/en/#download">Download the extension</a>
  &nbsp; · &nbsp; <a href="docs/usage.en.md">User guide</a>
</p>

![Sample queue showing task progress, speed and status](docs/images/tasks-en.png)

## Your first download

1. Choose the **Windows portable EXE** or **macOS DMG** on the official site. Run the EXE directly or drag the Mac app into Applications.
2. Click **License: inactive** on the bottom bar and enter your activation code. First activation sends the code and a device ID hash to the official licensing service. Source builds use the same service.
3. Click **Add download**. Paste a link or import a torrent, then confirm the filename and destination.

| Task | How it works |
| --- | --- |
| Files | Paste an HTTP or HTTPS link. Servers that support ranges and provide a validator allow parallel downloads and resuming. |
| BitTorrent | Open a torrent file or paste a magnet link. Search the folder tree and keep your selections across pages. |
| Video | Paste a video page, HLS playlist or DASH manifest. FFmpeg combines separate audio and video streams. |

Switch between English and Chinese in the sidebar. The app downloads additional components on demand for torrents and videos and checks their SHA-256 hashes before installation.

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
