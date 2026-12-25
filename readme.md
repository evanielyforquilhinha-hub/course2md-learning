# Course2MD Learning · 视频转笔记

把 **Bilibili、YouTube 或本地网课视频**整理成「上面看 PPT 截图、下面读老师讲解」的图文笔记（Markdown / HTML），有需要时再让 AI 按你的要求写成学习讲义。

> Turn Bilibili, YouTube, or local lecture videos into slide-screenshot Markdown / HTML notes and customizable AI study guides. Offline-first, captions-first, with local SenseVoice / Whisper / Qwen3 ASR or OpenAI-compatible APIs.

![Course2MD 工作台实机界面：左侧顺流选择笔记形式、语音转写与 AI 增强，右侧实时预览笔记成稿结构](docs/images/workbench-preview.png)

## 为什么要做这个工具

看网课时经常遇到一件事：听的时候觉得懂了，过几天复习或者写作业时，想不起老师是在哪一页 PPT 讲的，只好重新打开视频来回拖进度条。

这个工具做的事情很直接：把视频里的画面变化自动截出来，把字幕或讲课声音整理成文字，按时间对齐排成一份能直接翻看的笔记。如果觉得原话太碎或者想考前快速过一遍，可以顺手加上 AI 校对、开头摘要，或者生成分步学习讲义。

本项目基于开源项目 [mizorewww/course2md](https://github.com/mizorewww/course2md) 二次开发，保留原作者署名与 MIT 许可证，非官方发行版。

## 它能帮你做什么，好用在哪

1. **上面看画面，下面读讲解**
   自动提取课程 PPT 和板书关键帧，把对应时间段的文字排在图片下面，保存为可离线双击打开的 HTML 网页和 Markdown 文件，复习时不用再反复拉视频进度条。
2. **有字幕先用字幕，没字幕也能转文字，绝不偷偷下大模型**
   视频本身带字幕就直接提取，几秒出稿；没有字幕时支持两种方式自由切换：
   - **本机免费离线转写**：默认推荐 **SenseVoice**（约 255 MB，普通电脑 CPU 就能跑，中英混说准确），也可选 **Whisper Base / Small** 或 **Qwen3 1.7B**。所有模型只会在你看完大小和来源、手动点确认后才下载，也可以直接关联电脑里已有的模型文件夹。
   - **不想下载本地模型**：直接切到「在线语音接口」，内置 **硅基流动（免费额度）**、**Groq Whisper**、**OpenAI** 一键填好地址和模型，附带官网获取 API Key 入口，粘上密钥就能用。
3. **所见即所得，配置一步顺下来**
   工作台左侧顺流选择「笔记形式（带实时排版图示）→ 无字幕语音转写 → AI 整理与学习讲义」，右侧会实时画出精装书页成稿样张（图文黑板 / 纯文字时间轴、开头摘要、AI 精校和学习讲义风格，一眼就能看到差别）；需要文字来源策略、算力引擎或导出格式时，点右上角「高级选项」就会在当前页底部直接展开，不再跳转打断。支持「纸墨松绿（Paper）」浅色与「深色书房（Ink）」深色双主题。
4. **AI 校对、开头摘要、学习讲义按需开关，提示词直接改**
   - 不开 AI 也能直接生成完整的图文笔记或纯文字笔记，全过程留在本机。
   - 点亮「AI 学习讲义」即可直接在工作台切换 **标准讲义 / 考前速记提纲 / 费曼通俗讲解**，或直接改写教学提示词，所写内容实时同步预览。
   - 内置 **DeepSeek、硅基流动、通义千问、OpenAI、本机 Ollama（免 Key）、WorkBuddy（本机登录）** 一键预填（含官网获取 Key 直链），保存后自动用于生成学习讲义。
5. **只想要极简字幕工具，也有 20 KB 单文件版**
   如果你手上已经有 SRT / VTT 字幕文件，不用装任何依赖，下个 20 KB 的离线字幕版在浏览器里就能本地配图出笔记。

![开启 AI 学习讲义后直接在工作台选择风格并编辑教学提示词](docs/images/workbench-ai-preview.png)

![深色书房模式（Ink）下的工作台与实时成稿预览](docs/images/workbench-dark-preview.png)

## 适合什么人

- **刷专业课、考研课、网课录播的同学**：需要把 1～2 小时的课程变成可检索、带板书/PPT 截图的复习资料。
- **看 B 站 / YouTube 长教程自学编程、数理、外语的人**：不想边看视频边手动暂停截屏记笔记。
- **不想把本地课程或录屏传到第三方收费网站的人**：基础图文笔记和本地语音转写全部在自己电脑完成。
- **习惯把课程发给自己的 AI 助手讲解的人**：转换完成后会自动打包「AI 学习包（ZIP）」，里面整理好了截图和对应文字，直接拖给 ChatGPT、Claude、DeepSeek 等就能接着问。

<a id="download"></a>

## 怎么下载（选一个版本就行）

> **下载提醒**：请直接点下面链接或去右侧 [Releases](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases) 下载编译好的压缩包或程序，**不要点右上角绿色按钮里的「Code → Download ZIP」**（那是开发源码，里面没有 `.exe`）。

### 方案 A：完整桌面预览版（大多数人选这个）

支持 Bilibili / YouTube 链接、本地视频、无字幕本机/在线语音识别、AI 校对摘要与 AI 学习讲义。

- **[下载 Windows x64 桌面版 ZIP（v2.0.0-rc.19）](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/v2.0.0-rc.19/course2md-desktop-windows-AMD64.zip)**
- [查看全部平台包（Windows / Linux / macOS CLI）与 SHA256SUMS](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/tag/v2.0.0-rc.19)

下载后把 ZIP **完整解压到一个固定文件夹**，双击 `course2md-desktop.exe` 就能打开。
首次使用注意两件事：
1. 程序目前未购买商业代码签名，如果 Windows 弹出 SmartScreen 蓝色提示，点「更多信息 → 仍要运行」；下载后可对照发布页的 `SHA256SUMS` 核对文件哈希。
2. 提取视频截图和音频需要系统里有 `ffmpeg`（Windows 在终端运行 `winget install --id Gyan.FFmpeg -e` 即可装好）。

### 方案 B：极简离线字幕版（约 20 KB，已有 SRT / VTT 字幕选这个）

不需要安装 FFmpeg，不需要下载语音模型，也不联网，全程在本地浏览器里跑。

- **[下载 Windows x64 EXE（约 20 KB）](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.exe)**
- **[直接下载单页 HTML（Windows / macOS / Linux 通用）](https://github.com/evanielyforquilhinha-hub/course2md-learning/releases/download/captions-1.0.0/Course2MD-Captions.html)**

打开后点「选字幕」→ 可选对应的本地视频配图 → 点「生成笔记」→「保存笔记」。手上暂时没文件的话，打开后直接点 **看一份示例** 就能体验。[查看两个版本的区别与操作步骤](docs/INSTALL.md)

如果你已经不小心点了 `Code → Download ZIP`，解压后直接双击根目录里的 `00_立即体验.html` 就能打开字幕版。

<a id="agent-setup"></a>

## 懒得自己找文件？直接发一句话给你的 AI 助手

如果你电脑上在用 AI 助手（Claude Code、Codex、Cursor、WorkBuddy 等），把下面对应的一句话发给它，让它帮下成品并核对哈希：

**下载完整桌面版（推荐）：**

> 请按 https://github.com/evanielyforquilhinha-hub/course2md-learning/blob/main/AI_INSTALL.md 帮我下载「完整桌面版（Windows x64 ZIP）」，核对 SHA-256 并解压好，不要编译源码，完成后告诉我双击哪个文件。

**下载 20 KB 离线字幕版：**

> 请按 https://github.com/evanielyforquilhinha-hub/course2md-learning/blob/main/AI_INSTALL.md 帮我下载「离线字幕版」，核对 SHA-256，不要编译、不要装依赖，完成后告诉我打开哪个文件。

## 第一次用是什么流程

1. **放进课程**：打开软件直接就在「新建课程笔记」页，粘贴 B站 / YouTube 链接点「预览视频」，或者直接把本地视频拖进来。
2. **顺手选好方式**：
   - `1 笔记形式`：默认「图文笔记」保留 PPT 截图；如果只要文字、想最快出稿，切「纯文字笔记」。
   - `2 无字幕语音转写`：视频有字幕时会自动跳过这一步；没字幕时默认走本机 SenseVoice，也可以切 Whisper / Qwen3 或在线语音接口。
   - `3 AI 整理与学习讲义`：第一次可以先全不勾，直接出基础图文笔记看看效果；需要润色、摘要或分步讲义时再点亮对应开关，点一下常用服务名就能一键预填配置。
3. **开始转换并阅读**：点「开始转换」后在任务页能看到实时进度；完成后点开课程里的「点击阅读」就能在浏览器看图文笔记，想把资料发给外部 AI 继续提问，直接拿目录里的「发给AI讲解」ZIP 就行。[查看输出目录与学习包说明](docs/COURSE_MATERIALS.md)

| 功能 | 作用 | 生成结果 |
| --- | --- | --- |
| 图文笔记 | 提取关键帧画面并对齐课堂文字 | 带 PPT/板书截图的 HTML 网页 + Markdown |
| 纯文字笔记 | 跳过截图，有字幕时不下载视频 | 轻量纯文字大纲与逐字稿 |
| 文字校对（可选） | 修正同音错字、断句和口头禅，保留原意 | 更顺畅的课堂逐字稿 |
| 开头摘要（可选） | 先概括整节课主线与时间节点 | 课程概述、要点与时间大纲 |
| AI 学习讲义（可选） | 按你的提示词把每一页展开讲清楚 | 独立的学习讲义（支持公式排版与自定义风格） |

## 提示词可以按自己习惯改吗

可以。点亮「AI 学习讲义」后，可以直接在工作台切换 **标准讲义 / 考前速记提纲 / 费曼通俗讲解**，也可以点「自定义提示词」写成你自己的要求，比如：

> 我是第一次学这一章。先解释必要的概念，再按顺序讲例题。每一步说清“做什么、为什么这样做、得到什么”，不要跳过关键推导。

本次修改只作用于当前这节课；想让以后每节课都默认用这套写法，在「设置 → 生成笔记」里改默认教学提示词即可。

## 使用前需要了解的边界

- **AI 功能完全可选**：不配任何 API Key 也能正常生成完整的图文笔记和本机语音转写。
- **在线服务费用自理**：使用 DeepSeek、硅基流动、通义千问、OpenAI、Groq 等在线接口时，文字或音频会发往你选择的服务商，额度与费用以对应平台为准；用本机 Ollama 或已登录的本机 WorkBuddy 不需要额外填 API Key。[WorkBuddy 配置说明](docs/WORKBUDDY.md)
- **重要公式和推导记得对照原图**：语音识别和 AI 都有出错的可能，复习关键定理、符号和例题时建议扫一眼上面配好的原视频截图。
- **隐私与开源仓库边界**：本仓库不存放任何个人课程、笔记、账号凭据或私人提示词。提交 Issue 反馈问题时，记得遮住自己的 API Key 和个人账号信息。

## 更多文档与致谢

- [安装与版本区别说明](docs/INSTALL.md)
- [输出文件与 AI 学习包用法](docs/COURSE_MATERIALS.md)
- [WorkBuddy 本机接入配置](docs/WORKBUDDY.md)
- [交互改进与长课程性能记录](docs/UX_PERFORMANCE.md)
- [源码编译、启动与测试指南](docs/DEVELOPMENT.md)
- [仓库目录结构说明](docs/REPOSITORY_GUIDE.md)
- [讲义生成器说明](03_工具/学习讲义生成器/README.md)

感谢上游原项目 [mizorewww/course2md](https://github.com/mizorewww/course2md)。原版英文说明保留在 [README.upstream.md](README.upstream.md)，二次开发变更与来源见 [NOTICE.md](NOTICE.md)，开源许可见 [LICENSE](LICENSE) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

如果这个工具对你刷课复习有帮助，欢迎点个 Star；使用中卡在任何一步，欢迎到 [Issues](https://github.com/evanielyforquilhinha-hub/course2md-learning/issues) 留言反馈。
