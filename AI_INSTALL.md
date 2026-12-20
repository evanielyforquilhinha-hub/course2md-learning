# 给 AI 助手的下载说明

目标是让用户打开「视频转笔记 · 字幕版」。只下载成品，不编译。下载完成后停止。

1. 如果用户需要语音转文字、B 站链接或 AI 讲义，先说明本版仅接受已有 SRT/VTT，完整桌面安装包尚未发布。不要代装上游项目或把字幕版当成完整版。
2. 仅使用 [本仓库 captions-1.0.0](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/tag/captions-1.0.0) 的下列一个附件。在 Windows x64 默认选 EXE，其他系统、限制运行未签名程序的设备或用户偏好网页时选 HTML。两者都在浏览器里离线处理。
3. 下载到用户指定的新位置，默认使用下载目录。先写临时文件，核对 SHA-256 再改为原文件名。已有同名且哈希相同就复用，不同则保留原文件。链接失效、校验失败、权限不足时说明原因并停止。不要绕过系统安全提示。
4. 返回保存位置和文件名，告诉用户双击后点「看一份示例」。除非用户明确要求，不启动程序、不读取课程、不上传文件。

| 文件 | SHA-256 |
| --- | --- |
| [Course2MD-Captions.exe](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.exe) | `6b87933fb7f9b42f0d4d5d10a6a39323604ff8b5ce1b4efd7d8a673f8c3d20f3` |
| [Course2MD-Captions.html](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.html) | `76dd9c158ed695ffe357f9bf9285a4790ac0a1c28a75dd84a8cfcbb5a6785e73` |

无需管理员权限。不要克隆仓库、下载源码包、安装开发工具或媒体工具、拉取模型、修改系统设置、登录账号、索取密钥或调用付费服务。
