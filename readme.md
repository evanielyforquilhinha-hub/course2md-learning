# 视频转笔记

**AI 网课学习助手：上面看 PPT，下面读讲解。**

Course2MD Learning · Video to Notes & AI Study Guides

<a id="download"></a>

## 直接下载（选一个即可）

> **注意**：请直接点下方成品链接或去右侧 [Releases](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases) 下载，**不要点右上角「Code → Download ZIP」**（那是开发源码，里面没有 `.exe`）。

### 1. 完整桌面预览版（推荐：B站 / YouTube / 本地无字幕语音识别 / AI 讲义）

**[Windows x64 下载桌面版 ZIP（v2.0.0-rc.17）](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.17/course2md-desktop-windows-AMD64.zip)**　 · 　[查看全部版本与 SHA256SUMS](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/tag/v2.0.0-rc.17)

解压后双击 `course2md-desktop.exe` 即可直接进入「添加课程」界面，**无需登录、无需 API Key、不会自动下载大模型**。无字幕视频默认推荐本机轻量 **SenseVoice**（约 255 MB，CPU 即可流畅运行），仅在你确认后按需下载。程序未签名，如遇 Windows SmartScreen 拦截点「更多信息 → 仍要运行」；需系统已安装 FFmpeg。

### 2. 离线字幕版（极简 20 KB，适合已有 SRT / VTT 字幕）

**[Windows x64 下载 EXE · 约 20 KB](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.exe)**　 · 　[直接下载 HTML](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.html)　 · 　[让 AI 帮我下载](#agent-setup)

双击打开 → 选 SRT 或 VTT 字幕 → 可选同一节课的视频 → 生成并保存笔记。

两种文件功能相同，选一个就够了。EXE 未签名，在默认浏览器打开本地页面。遇到系统拦截请选 HTML。无需安装、登录或下载模型。手上没文件？打开后点 **看一份示例**。[查看版本区别和操作步骤](docs/INSTALL.md)

已不小心点了 Code → Download ZIP？解压后双击根目录的 `00_立即体验.html` 就能直接试用字幕版。

<a id="agent-setup"></a>

### 复制给 AI 助手

> 请按 https://github.com/evanielyforquilhinha-hub/course2md-learning/blob/main/AI_INSTALL.md 下载视频转笔记字幕版。只取成品并核对校验值，不编译、不安装依赖、不下载模型。完成后告诉我双击哪个文件。

## 完整桌面版能做什么

看课时听懂了，复习时却想不起老师在哪一页讲过？这个工具会从课程里
提取画面，把字幕或讲课声音整理成文字。支持 Bilibili、YouTube 和本地
视频；你可以对着 PPT 截图看讲解，也可以让 AI 按你的要求，再整理成
一步一步的学习讲义。适合自学网课、补课和考前复习。

基于 [mizorewww/course2md](https://github.com/mizorewww/course2md) 二次开发，
保留原作者署名与 MIT 许可证，非官方发行版。

![从添加课程、整理图文到打开笔记复习的三步流程](docs/images/workflow.svg)

### 复习时怎么用

- **把图和讲解放在一起。** 复习时，对照课堂画面看对应文字。
- **少读一点废话。** 按需开启校对，修正识别错误、删掉无意义的语气词。
- **把“老师说过什么”变成“我该怎么理解”。** 开启学习讲义，让 AI 解释
  概念、展开步骤，也可以按你的要求补充例子和练习。
- **按自己的方式整理。** AI 服务、模型和教学提示词都可以选择，课堂
  笔记与 AI 讲义分别保留。

“转录”就是把讲课声音变成文字；“学习讲义”则会在文字基础上进一步
整理和解释。两者不是同一件事。

![讲义结构示意：上方看课堂图片，下方阅读对象、计算步骤和结果](docs/images/study-guide.svg)

*图片使用专门编写的合成内容，说明阅读方式，不是真实课程截图或实际 AI 生成结果。*



## 一节课结束后，去哪找资料？

导入时可以直接看到文件位置。分类只用来整理笔记库。完成后，打开课程文件夹里的「点击阅读」就能看图文笔记。想把截图和字幕交给自己的 AI 讲解，打开「发给AI讲解」里的 ZIP 即可。[学习包使用说明](docs/COURSE_MATERIALS.md)

已经生成过讲义的课程，可从阅读页直接打开。校对时显示已发送的批次，等待服务返回期间不会把发送数算成完成数。

[交互改进与长课程性能测试](docs/UX_PERFORMANCE.md)

<a id="first-use"></a>

## 第一次怎么用？

下面是桌面版流程。使用字幕版时，只需选字幕和本地视频，在页面内生成并保存笔记。

### 1. 添加一节课

进入“添加课程”，粘贴 YouTube / Bilibili 课程链接，或选择本地视频。
在线课程先预览，确认是你要处理的内容。

### 2. 选好这次要怎么整理

右侧“处理选项”决定这节课怎么处理。第一次可以先生成普通笔记，
确认图和文字能正常出来，再根据需要开启 AI。

| 选项 | 用通俗的话说 | 你会得到什么 |
| --- | --- | --- |
| 普通图文笔记 | 留下画面和课堂文字 | 按课堂顺序排列的截图与字幕或转录 |
| 文字校对 | 把明显的错字、断句和口头填充整理一下 | 更顺畅的课堂文字，尽量保留原意 |
| 开头摘要 | 先告诉我这节课讲了什么 | 一段概述、几个要点和时间大纲 |
| AI 学习讲义 | 像写教材一样，把这一页讲清楚 | 结合截图的概念解释、步骤和练习 |

后三项可以分别开关。**关掉学习讲义，不等于关掉文字校对或摘要。**

如果想用 AI，先在“设置 → 服务与账号”配置服务，再回到添加课程页
选择本次使用的服务和模型。API Key 是服务商给你的访问凭证，可以把它
理解成“调用模型的钥匙”，不要分享给别人。

**已经在用 WorkBuddy？** 可以通过本机 CLI 使用已登录账号，无需再填
API Key。先安装并登录 WorkBuddy，再在服务设置中选择它；模型从当前
候选列表中选择，是否可用以测试和账号权限为准。[查看配置步骤](docs/WORKBUDDY.md)。

### 3. 开始转换，完成后打开笔记

确认选项后点击“开始转换”，在任务里查看进度。普通笔记生成后即可
阅读；如果开启了学习讲义，还会继续完成 AI 整理。生成过的讲义可以
直接打开，需要重做时再主动选择“重新生成”。

## 提示词可以自己改吗？

可以。**提示词就是你交给 AI 的整理要求**，不需要学会写程序。
例如，你可以这样要求：

> 我是第一次学这一章。先解释必要的概念，再按顺序讲例题。
> 每一步说清“做什么、为什么这样做、得到什么”，不要跳过关键推导。

在设置里修改默认教学提示词，后面的新课程就能沿用；添加课程时也能
只修改这一次的要求。已有讲义不会因为修改默认值而自动重写。

## 使用前，了解这几件事

- **AI 是可选的。** 不开启文字校对、摘要和学习讲义，也能通过字幕或
  语音识别生成普通笔记。语音识别方式需要单独选择。
- **费用看你选的服务。** 软件可连接 OpenAI 兼容 API、本地 Ollama、
  Codex 订阅通道和 WorkBuddy 本机 CLI；可用模型、额度与费用以对应服务为准。
- **公式也需要核对。** 学习讲义支持公式排版，但识别和 AI 都可能出错，
  重要符号、题目条件和推导请对照原图检查。
- **公开仓库不放私人资料。** 本仓库不包含个人课程、笔记、账号凭据
  或私人提示词。使用在线 AI 时，相关文字和图片会发给你选择的服务。

## 想了解更多？

- [下载与配置教程](docs/INSTALL.md)：两种文件怎么选、怎么下载和保存。
- [开发、启动与测试](docs/DEVELOPMENT.md)：从源码构建程序的完整步骤。
- [仓库目录说明](docs/REPOSITORY_GUIDE.md)：每个文件夹放什么，哪些资料不该提交。
- [讲义工具说明](03_工具/学习讲义生成器/README.md)：教学模板、公式排版和测试。
- [WorkBuddy 配置](docs/WORKBUDDY.md)：使用本机登录账号，处理截图和字幕。

感谢原项目 [mizorewww/course2md](https://github.com/mizorewww/course2md)。
原版说明保留在 [README.upstream.md](README.upstream.md)，其中的安装包
链接属于上游版本。来源与修改说明见 [NOTICE](NOTICE.md)，授权见
[MIT License](LICENSE) 和 [第三方许可说明](THIRD_PARTY_NOTICES.md)。

如果这个工具帮到了你，欢迎点个 Star；遇到问题，可以在
[Issues](https://github.com/evanielyforquilhinha-hub/course2md-learning/issues)
告诉我们你在哪一步卡住了。提交截图和日志前，请遮住账号、密钥和私人课程内容。
