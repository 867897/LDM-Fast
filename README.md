<p align="center">
  <img src="src-tauri/icons/icon.png" alt="LDM Fast" width="84">
</p>

<h1 align="center">LDM Fast</h1>

<p align="center"><b>在 Windows 和 macOS 上，用一个队列管理文件、种子和视频下载。</b></p>

<p align="center"><b>简体中文</b> · <a href="README.en.md">English</a></p>

<p align="center">
  <a href="https://ldmfast.com/#download"><img alt="Desktop 0.4.64" src="https://img.shields.io/badge/Desktop-0.4.64-1565c0?style=flat-square"></a>
  <a href="browser-extension/README.md"><img alt="Extension 0.3.14" src="https://img.shields.io/badge/Extension-0.3.14-087f74?style=flat-square"></a>
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/License-MITNC--1.0-6441a5?style=flat-square"></a>
</p>

<p align="center">
  <strong><a href="https://ldmfast.com/#download">官网下载 Windows / macOS 客户端</a></strong>
  &nbsp; · &nbsp; <a href="https://ldmfast.com/#download">官网下载浏览器扩展</a>
  &nbsp; · &nbsp; <a href="docs/usage.md">使用指南</a>
</p>

![下载队列示例，显示进度、速度和任务状态](docs/images/tasks-zh.png)

## 第一次下载

1. 从官网选择 **Windows 便携版** 或 **macOS DMG**。在 Windows 上直接运行 EXE，在 Mac 上把应用拖入“应用程序”。
2. 在客户端底部点击 **授权：未激活**，输入激活码。首次激活会向官网授权服务提交激活码和机器码哈希。自行编译的客户端也使用这项服务。
3. 点击 **添加下载**，粘贴链接或导入种子。确认文件名和保存位置后开始下载。

| 任务 | 可以怎么用 |
| --- | --- |
| 普通文件 | 粘贴 HTTP 或 HTTPS 直链。服务器支持分段并提供强 ETag 或 Last-Modified 时，可以并行下载、暂停后续传。 |
| BT | 导入本地种子或粘贴磁力链，在目录树中搜索并勾选文件。翻页后仍保留选择。 |
| 视频 | 粘贴视频页面、HLS 或 DASH 地址。视频和音频分开时，程序会调用 FFmpeg 合并。 |

在左侧栏切换中英文。首次使用 BT 或视频功能时，客户端按需下载第三方组件，安装前校验 SHA-256。

<table>
<tr>
<td width="34%" align="center"><img src="docs/images/extension-zh.png" width="310" alt="浏览器扩展选择画质"></td>
<td valign="middle">

<h3>把浏览器中的视频加入下载队列</h3>

1. 在客户端的 **设置 → 浏览器视频识别** 中复制配对码。
2. 打开扩展右上角的 **设置**，粘贴配对码并保存。
3. 打开视频页，点击 **识别当前视频**，选好画质后点击 **添加到 LDM Fast**。

[安装与配对指南](browser-extension/README.md) · [权限与隐私](browser-extension/STORE-SUBMISSION.md)

</td>
</tr>
</table>

扩展支持 Chrome、Edge 等 Chromium 浏览器。识别或添加视频时，扩展可将当前支持站点的 Cookie 发送给本机客户端。上图使用示例任务和视频信息。

## 从源码构建

Windows 需要 Node.js 24、npm、Rust stable（MSVC）、Visual Studio C++ Build Tools 和 WebView2。在仓库根目录执行以下命令。[macOS 构建与测试](MAC-TEST.md)

```sh
npm ci
npm run build
npm run tauri build -- --no-bundle
```

最后一条命令会把前端打进便携版 EXE。单独打包扩展可运行 `python tools/prepare-release.py`，得到 `release/LDM-Fast-Extension.zip`。[构建依赖与测试文件](docs/usage.md#开发与验证)

## 许可协议

© 2026 867897。本项目的原创内容采用 [MIT + NO CLAUDE（MITNC-1.0）](LICENSE)。第 2 条限制 Anthropic 及条款列明的关联主体和系统使用，属于源码可见许可。第三方代码、二进制文件和图标各自适用原有条款。[QuickJS-NG 许可](third_party/quickjs-ng-LICENSE.txt) · [协议原文](https://github.com/the-shop/mitnc/blob/v1.1/versions/MITNC-1.0/LICENSE)

## 致谢

感谢以下开源项目的维护者和贡献者。

- [Tauri](https://tauri.app/)、[Rust](https://www.rust-lang.org/)、[Tokio](https://tokio.rs/)、[reqwest](https://github.com/seanmonstar/reqwest) 和 [Vite](https://vite.dev/) 支持桌面窗口、网络传输和前端构建。
- [rqbit](https://github.com/ikatson/rqbit) 负责解析种子元数据、连接节点和下载选中的文件。
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) 和 [QuickJS-NG](https://github.com/quickjs-ng/quickjs) 支持视频解析和 JavaScript 执行。抖音插件参考了[上游贡献](https://github.com/yt-dlp/yt-dlp/pull/17826)。
- [FFmpeg](https://ffmpeg.org/) 负责音视频合并与转码。感谢 [Windows 构建项目](https://github.com/yt-dlp/FFmpeg-Builds) 和 [macOS 构建项目](https://github.com/binmgr/ffmpeg) 提供预编译组件。
