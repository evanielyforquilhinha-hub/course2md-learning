# 给 AI 助手的下载说明

本页用于让 AI 助手帮用户快速拿到可运行成品，**只下载成品并核对 SHA-256，不编译源码、不自动下载大模型**。

## 先确认用户要哪个版本

- 用户需要 **Bilibili / YouTube 链接、本地视频、无字幕语音转写（SenseVoice / Whisper / Qwen3 / 在线接口）或 AI 校对/学习讲义** → 选 **方案 A：完整桌面版（v2.0.0-rc.18）**。
- 用户**已经有 SRT / VTT 字幕**，只需要轻量离线配图工具、不想装任何依赖 → 选 **方案 B：离线字幕版（captions-1.0.0）**。
- 如果用户没说清楚，默认优先按用户原话选择；原话未指明且在 Windows x64 下，选 **方案 A（完整桌面版）** 并说明还提供 20 KB 字幕版可选。

## 方案 A：完整桌面预览版（v2.0.0-rc.18）

发布页：https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/tag/v2.0.0-rc.18

| 平台与文件 | 下载链接 | SHA-256 |
| --- | --- | --- |
| Windows x64 完整桌面版（推荐） | [course2md-desktop-windows-AMD64.zip](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.18/course2md-desktop-windows-AMD64.zip) | `c73d70f4441286050e71dc635df19e10ff26ba02d188cdad134e4cb1d783f9ee` |
| Linux x64 完整桌面版 | [course2md-desktop-linux-x86_64.tar.gz](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.18/course2md-desktop-linux-x86_64.tar.gz) | `ae0ef4ed2b56fb31b82d54349a14838d8299b9249c5d7565dbfe5045e88ff2fa` |
| Windows x64 CLI | [course2md-windows-x86_64.exe](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.18/course2md-windows-x86_64.exe) | `af3c96dcb3208615ee1b8c51e9c69ba8e516d6e04f7250b1f76366cfe3bb4a0e` |
| macOS Apple Silicon CLI | [course2md-macos-arm64](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.18/course2md-macos-arm64) | `03ff61fb273ef1f5af4a57ff4d760ebaeaa07f748ad594c43b62fcba20954a52` |
| 完整校验文件 | [SHA256SUMS](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.18/SHA256SUMS) | 发布页实时校验基准 |

执行步骤：
1. 下载对应压缩包到用户指定目录（默认系统下载目录），先写临时文件，核对 SHA-256 一致后再保留。
2. 将压缩包完整解压到一个独立文件夹（不要只把 `.exe` 单独拖出来，同目录的引擎和工具文件需一起保留）。
3. 提醒用户：
   - 双击解压目录里的 `course2md-desktop.exe`（Linux 运行 `./course2md-desktop`）即可使用；
   - 如需截图与音频提取且系统未安装 `ffmpeg`，告知用户可运行 `winget install --id Gyan.FFmpeg -e`（Windows）或 `brew install ffmpeg`（macOS）；
   - 未签名程序遇 Windows SmartScreen 拦截时由用户自行决定是否点「更多信息 → 仍要运行」，不要尝试绕过系统安全提示。

## 方案 B：离线字幕版（captions-1.0.0，约 20 KB）

发布页：https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/tag/captions-1.0.0

| 文件 | 下载链接 | SHA-256 |
| --- | --- | --- |
| Windows x64 EXE | [Course2MD-Captions.exe](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.exe) | `6b87933fb7f9b42f0d4d5d10a6a39323604ff8b5ce1b4efd7d8a673f8c3d20f3` |
| 跨平台单页 HTML | [Course2MD-Captions.html](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.html) | `76dd9c158ed695ffe357f9bf9285a4790ac0a1c28a75dd84a8cfcbb5a6785e73` |

执行步骤：
1. Windows x64 默认下 EXE；macOS / Linux、受限设备或用户偏好网页时下 HTML。两者功能相同，全程在本地浏览器离线处理。
2. 核对 SHA-256 后返回保存路径，告诉用户双击打开后先点「看一份示例」体验。

## 严格禁止事项

- 不要克隆仓库或下载源码包编译。
- 不要私自下载语音识别大模型或修改系统全局设置。
- 除非用户明确要求，不要自动启动程序、读取用户本地课程文件、索取账号或 API Key。
- 链接失效、校验不通过或权限不足时直接如实说明并停止。
