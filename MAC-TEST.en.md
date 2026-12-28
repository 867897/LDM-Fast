[简体中文](MAC-TEST.md)

# LDM Fast 0.4.64 macOS build and test guide

## Build

1. On a Mac, install the Xcode command line tools with `xcode-select --install`.
2. Install Node.js 24, npm and stable Rust with rustup.
3. Run `bash build-macos.sh` in the project root for a universal build. Use `bash build-macos.sh apple` for Apple Silicon or `bash build-macos.sh intel` for Intel.
4. Look for the app and DMG under `src-tauri/target/<target>/release/bundle/`. The script builds an unsigned app. Sign and notarize the app for public distribution.
5. On first use, verify that BT and video components download from their upstream GitHub projects and pass SHA-256 checks.

You can also run **Build macOS package** manually in Actions. Its universal DMG is a workflow artifact. Public downloads are on the [official website](https://ldmfast.com/en/#download).

## Test on both architectures

- Record `uname -m`, macOS version, whether the app opens and whether a machine ID appears.
- With a test code and a working activation service, activate, relaunch and check the activation status. Downloading requires activation.
- Copy a regular page URL and then a direct file link. Only the latter should prompt for a file download.
- Use a test magnet link you control to check file selection and metadata caching.
- Test a local torrent, a direct HTTP file and a video. Pause and resume, open a completed file and reveal its folder.
- Verify that the BT engine, video extractor and FFmpeg run after installation. Record any errors and redact sensitive details from screenshots.

## Updates and distribution

The app checks `/api/version/macos` on the official website and opens the DMG URL in the browser. Test the packaged app on both architectures before distributing it.

[Tauri app bundles](https://v2.tauri.app/distribute/macos-application-bundle/) · [DMGs](https://v2.tauri.app/distribute/dmg/) · [Signing and notarization](https://v2.tauri.app/distribute/sign/macos/)
