[English](MAC-TEST.en.md)

# LDM Fast 0.4.64 macOS 构建与测试

## 构建所需

1. 一台 Mac，安装 Xcode Command Line Tools：`xcode-select --install`。
2. 安装 Node.js 24 与 npm，以及 Rust stable（rustup）。
3. 首次使用 BT 或视频功能时，从各组件的 GitHub 发布页下载 Mac 组件并核对固定 SHA-256。
4. 在仓库根目录运行 `bash build-macos.sh`。默认构建通用版；`bash build-macos.sh apple` 或 `bash build-macos.sh intel` 分别构建单架构版。
5. 构建结果在 `src-tauri/target/<目标架构>/release/bundle/`。将 `.app` 或 `.dmg` 交给两种 Mac 测试。

也可以手动运行 Actions 中的 `Build macOS package` 工作流。构建完成后，从该次运行的产物中取回通用测试 DMG。面向用户的安装包由[官网](https://ldmfast.com/#download)提供。

本地私测可以先不配置 Apple Developer ID；通过浏览器分发给其他人时，为避免 Gatekeeper 警告，需要开发者签名和公证。测试者如果看到未验证开发者提示，可按 macOS 的“隐私与安全性”界面打开。

## 需要验证

- 两种架构分别记录 `uname -m`、macOS 版本、是否能启动、机器码是否显示。
- 激活服务已上线且有测试激活码时，验证激活、重启后仍为已激活；服务未上线时下载入口会被激活限制，不能完成下载测试。
- 普通网页复制后无下载提示；真实文件直链复制后出现提示。
- 使用自己的测试磁链检查文件列表和元数据缓存。
- 测试 `.torrent` 文件、普通 HTTP 文件、视频链接，以及暂停、继续、打开文件和保存目录。
- 首次下载组件后确认 BT、视频解析和 FFmpeg 都能执行；把报错原文和界面截图反馈回来。

## 更新与分发

- Mac 版从官网 `/api/version/macos` 检查独立版本，在浏览器打开对应版本的 DMG。
- 没有 Mac 原生构建和签名结果前，源码包不能直接当成可安装应用分发。

参考：[Tauri macOS 构建](https://v2.tauri.app/distribute/macos-application-bundle/)、[DMG](https://v2.tauri.app/distribute/dmg/)、[签名和公证](https://v2.tauri.app/distribute/sign/macos/)。
