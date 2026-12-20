# Windows x64 便携版 · 维护者说明

普通用户请看 [两种打开方式](../../docs/INSTALL.md)。这里是 **本机验证工具**，不是 GitHub 发布流程。

## 在隔离目录组装

需要 Windows x64、.NET Framework 4.x 中的 C# 编译器、Python 3.11+。先准备两个明确来源：

- `--native`：同一次构建的 `course2md-desktop.exe`、`course2md.exe` 及图标、主题等许可文件。**不要指向整个用户目录**。
- `--runtime`：经维护者审查的原始运行库目录，子路径与 `runtime.lock` 一致。打包器只复制清单内文件，逐个比对 SHA-256；媒体工具、Python、Node、llama 组件和对应许可不在 Git 中。更换版本须同步核查来源、许可和此清单，不能根据用户正在使用的软件目录生成白名单。

在仓库根目录运行，输出必须是**新文件**：

```powershell
python -X utf8 -B tools/windows/build_portable.py --native "D:\Build\native" --runtime "D:\Build\reviewed-runtime" --out "D:\Build\test\Course2MD-Windows-x64.zip"
python -X utf8 -B tools/windows/smoke_portable.py "D:\Build\test\Course2MD-Windows-x64.zip"
```

只在你信任的自建包上运行测试。它会解压到一次性目录、在受限 PATH 和新应用配置下启动自己的窗口、等到响应后关闭本次窗口；不要传入未知 ZIP。它用随包 FFmpeg 生成 12 秒合成课，用同名 SRT 验证引擎产生截图、HTML 和学习包，并检查缺字幕时停止以及没有模型文件。可加 `--check-only` 跳过真实窗口（仍调用启动器初始化并运行媒体测试）。这不是干净虚拟机，不证明所有 Windows 版本和运行库条件都满足。

## 首开行为

双击根目录启动器：先验证解压结构，再为**全新**配置写入仅字幕模式、关闭 AI 的默认值并跳过设置导览。引擎与 GUI 均读取同一独立配置。已有配置不覆写，用户可手动开启识别、设置账号。启动器不下载模型，缺失字幕会提示主动切换。没有隐藏自动化安装器或从网络拉取可执行文件的步骤。

## 发布前仍需做的事

- 正式候选在构建期间把同一份冻结源码包、CLI 和桌面 EXE 的 SHA-256 写入构建记录。
  打包另加 `--release-source-bundle`、`--native-build-receipt`、`--expected-receipt-sha256` 三项，
  其中最后一项由已审批的**构建作业交接**提供，不能按本地 EXE 重新编一个记录再计算。
  这是防止混装两个 EXE 或把旧 EXE 标作新源码的校验，不是证明二进制来自源码、签名或发布授权。
  提供构建记录时还会扫描两个 EXE 内常见的用户目录与编译路径。命中后请在独立构建目录对源码和依赖统一使用 Rust 的 `--remap-path-prefix` 重新编译。仍需人工审核剩余字符串和附件。
  仅在本地测试时可以省略这三个参数。正式构建需要同时提供三项。
- 对实际暂存的 CLI EXE，正式构建候选应给上述打包命令加 `--require-long-path-engine`。没有内嵌 longPathAware=true 的旧引擎只可私下用于回归，不能通过此门；读的是 EXE 资源，不执行 EXE。它单独不能证明长路径已可用，仍须做干净系统和短/长路径实跑，不改系统长路径开关作为修复。参考 [Microsoft 长路径说明](https://learn.microsoft.com/en-us/windows/win32/fileio/maximum-file-path-limitation)。
- 从公开目标版本重新编译并与源清单对应。清理构建路径、个人资料和嵌入式调试信息，核查第三方授权、所需源代码交付、NOTICE 与相应构建配置，见 [许可范围](../../THIRD_PARTY_NOTICES.md)。不应直接发布本地调试包。
- 在独立的无开发工具 Windows 虚拟机上检查系统运行库、显示环境、首次下载、解压、启动、实际无字幕识别及升级；用相同机器、网络和输入对照后再谈耗时倍数。
- 按项目要求完成签名、哈希核对和发布授权后，才在本分支的 Releases 上传成品与校验值，同时更新首页状态。绿色 Code 下的 ZIP 仍是源码，不要把成品和用户配置提交进 Git。

## 只读验包（维护者，不是用户安装步骤）

在隔离副本中构建后，先不启动任何随包程序：

```powershell
python -X utf8 -B tools/windows/smoke_portable.py "D:\Build\test\Course2MD-Windows-x64.zip" --inspect-only
```

该模式在读取时核对同名 SHA-256、内部清单是否逐件完整、必需入口、运行库锁及 OpenSSL 一对 DLL 和对应许可。不解压、不执行包内代码。未知开关直接拒绝。没有标志会真正启动验证；`--check-only` 仍会运行启动器和媒体工具。两类动态验证只限可信自建包，不接受关闭断言的 Python。**校验值不是签名**，不要用包旁边的一张清单证明发布者身份。

当前 Windows 嵌入式 Python 3.14.8 x64 的 libcrypto-3.dll 和 libssl-3.dll 来自同一版本 OpenSSL 3.5.9。随源码锁定[原始许可](https://raw.githubusercontent.com/openssl/openssl/openssl-3.5.9/LICENSE.txt)，打包时按原字节放入 `许可与来源/LICENSE-openssl-3.5.9.txt`；更新时必须一同复核两个 DLL 和对应版本的许可。更早的测试 ZIP 缺此单列文件，须重新构建，不要直接上传。

## 单独构建离线字幕版

在 Windows x64 下用 Python 3.11+ 和 .NET Framework 4.x 的 csc 构建。此目标只嵌入仓库根目录的字幕页面，不包含桌面引擎、模型和用户配置。

```powershell
python -B tools/windows/build_captions.py D:\Build\captions
python -B -X utf8 tools/windows/smoke_captions.py D:\Build\captions\Course2MD-Captions.html D:\Build\captions D:\Tools\ffmpeg.exe
```

第二条命令仅用于开发测试，需要 Chrome 和 FFmpeg。发布前核对 EXE 提取的页面与 HTML 附件逐字节一致，更新 AI_INSTALL.md 的固定版本及两个哈希值。附带 SHA256SUMS.txt，不替换已有版本。
