[简体中文](README.md)

# LDM Fast Video Detector 0.3.14

[Download the app and extension](https://ldmfast.com/en/#download) · [Permissions and privacy](STORE-SUBMISSION.en.md) · [Project home](../README.en.md)

This extension detects videos on YouTube, Bilibili, Douyin, TikTok and X. It works with Chrome, Edge, Brave and other Chromium browsers. It uses the desktop app to preview video titles and available qualities. Firefox requires a separate port.

## Install and pair

1. Extract the extension ZIP into a folder you can keep. If you cloned the repository, use `browser-extension/` directly.
2. Open `chrome://extensions` in Chrome or `edge://extensions` in Edge.
3. Enable **Developer mode**, choose **Load unpacked**, then select the folder containing `manifest.json`.
4. Run LDM Fast. Open **Settings → Browser video detection** and click **Copy pairing code**. In the extension, open **Settings**, paste the code and save.
5. Open a video and select **Detect current video**. Review the title and quality, then click **Add to LDM Fast**.

For a direct file, right-click a link and choose **Download this link with LDM Fast**.

<p align="center"><img src="../docs/images/extension-en.png" width="320" alt="Sample video in the extension with 1080p selected"></p>

## Pairing and privacy

Keep the app running. Preview and add requests go to `127.0.0.1:17865` on this computer. Cookie access covers the listed video sites. The cookie count includes preferences and session entries. It does not count accounts. Sign in to the site in the same browser for content that requires an account. Site changes can affect detection. DRM is unsupported.

The browser stores the pairing code locally. On Windows the desktop app may keep task cookies under `%LOCALAPPDATA%\LSRDownload\video-cookies` until the task finishes or is removed, so paused tasks can resume. Keep the pairing code and cookie files private.

The popup follows the browser language and supports Simplified Chinese, Traditional Chinese and English. Other languages fall back to English. **Download app** beside the version opens the [official downloads page](https://ldmfast.com/en/#download).

## Updates and troubleshooting

If `chrome.cookies` is unavailable, reload the extension on the browser’s extensions page and check that the popup shows v0.3.14. If the browser still uses an older permission list, remove the extension, load the folder again and repeat pairing.

Store installations receive approved updates automatically. For unpacked installations, replace the files and reload manually. Before a store update, increment the manifest version and build a new ZIP with `manifest.json` at its root.

## Site tips

- **X.** Paste an `x.com/.../status/...` or `twitter.com` post URL. In a timeline, detection looks for the playing video and its parent post. If it cannot find the post, copy the post’s share link.
- **YouTube and Bilibili.** The extension first checks the player for available qualities. On YouTube it also checks the page’s initial data before falling back to local yt-dlp. The popup reports the path used. YouTube prefers MP4 video and M4A audio and saves an MP4.
- **TikTok.** On the home feed, start playback before detection. If the player cannot be identified, paste the video’s share link. The feed URL alone does not identify a video.
- **Douyin.** A valid `modal_id` in a featured, profile or history URL identifies the video. In a feed, the extension checks the visible player. Start playback or paste the share link if needed.
