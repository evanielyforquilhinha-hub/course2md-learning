# 视频转笔记 · 第一次使用

**有 SRT 或 VTT 字幕就能用。** 只有字幕可以生成文字笔记，配上视频可以生成带截图的图文笔记。文件留在本机。

## 只下载一个文件

- Windows 10 / 11 x64 可选 [Course2MD-Captions.exe](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.exe)。双击后默认浏览器打开字幕版，看到「把课堂字幕变成笔记」就成功了。无需管理员权限。程序未签名，如果被拦截，直接用下一项。
- 其他系统或希望直接用浏览器，请下载 [Course2MD-Captions.html](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.html)，用 Edge 或 Chrome 打开。
- 如果已经下载了 Code → Download ZIP，解压后打开根目录的「00_立即体验.html」。源码 ZIP 里没有 EXE，无需编译。

## 做第一份笔记

1. 点「看一份示例」。页面会出现两张图和对应讲解。点「清空」换成自己的课程。
2. 点「选字幕」，例如选「第一课.srt」。支持 UTF-8 和带字节序标记的 UTF-16。
3. 需要配图就再选对应的本地视频，例如「第一课.mp4」。建议用浏览器能播放的 MP4 或 WebM。
4. 点「生成笔记」，再点「保存笔记」。到浏览器下载列表找「第一课-笔记.html」，双击就能离线复习。关页面前记得保存。

每约 30 秒按字幕分段截图，长视频自动加大间隔，最多 121 张。字幕上限 8 MB。截图与文字对不上时，先确认视频和字幕是同一个剪辑版本。

## 只有视频怎么办？

先从课程平台导出字幕。公开字幕版没有语音识别、在线链接解析或 AI 讲义。完整桌面版还在测试，[发布页](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases) 有新版本时会单独标明。已有字幕不需要千问模型。

## 删除与更新

HTML 版删除下载的文件即可。EXE 版会在本机 `%LOCALAPPDATA%\Course2MD\Captions` 写入随附页面，可以关闭页面后删除 EXE 和该目录中的缓存页面。已另存的笔记不受影响。

[返回首页](../readme.md) · [给 AI 的下载说明](../AI_INSTALL.md) · [仅开发者需要的构建步骤](DEVELOPMENT.md)
