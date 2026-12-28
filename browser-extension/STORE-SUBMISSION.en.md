[简体中文](STORE-SUBMISSION.md)

# Chrome Web Store submission notes · 0.3.14

[Installation](README.en.md) · [Website](https://ldmfast.com/en/)

From the repository root, run `python tools/prepare-release.py` and submit `release/LDM-Fast-Extension.zip` with `manifest.json` at the root. For an update, increment the extension version, upload the complete ZIP and submit it for review.

## Single purpose

Identify the current YouTube, Bilibili, Douyin, TikTok or X video and send the chosen download to the local LDM Fast client. The extension can display the video title and available qualities before a task is added.

## Permissions

| Permission | Use |
| --- | --- |
| `tabs` | Read the active URL and show a badge when the tab matches a supported site. |
| `scripting` | Inspect the current player for links, title and available qualities after a user action. |
| `cookies` | Read cookies for the supported video site during detection or when sending a task. |
| `storage` | Save the local pairing code in the browser. |
| `contextMenus` | Offer **Download this link with LDM Fast** on links. |
| Supported video hosts | Access player information and cookies within the host list in [manifest.json](manifest.json). |
| `127.0.0.1:17865` | Send preview and download requests to the desktop client on this computer. |

The context menu sends the selected link to the desktop app. On tab updates the badge reflects the site URL. Reading cookies requires the user to detect or add a video.

## Draft privacy disclosure

Publish a public HTTPS privacy policy and enter its URL in the Chrome developer dashboard. Include the operator’s contact details and verify that the disclosures reflect the deployed product. Site cookies can contain authentication information.

> LDM Fast Video Detector checks the tab URL to show a supported-site badge. When you click **Detect current video** or **Add to LDM Fast**, the extension may read the video URL, player information and cookies for that site. It sends preview and download requests to LDM Fast on this computer at `127.0.0.1:17865`. The context menu sends the selected link. The extension stores the pairing code locally and does not store cookies in browser extension storage. The desktop client may keep local task cookie files for resuming until a task finishes or is deleted. The extension has no advertising or analytics and does not sell user data. The desktop app contacts the source sites to retrieve the requested media.
