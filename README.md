# kyoto-focus-LMG · 京都专注轻机枪

- GitHub：<https://github.com/clealove4396/kyoto-focus-LMG>
- Gitee：<https://gitee.com/clealove4396/kyoto-focus-LMG>
- Windows 包：[GitHub Release](https://github.com/clealove4396/kyoto-focus-LMG/releases/tag/v0.3.0) · [Gitee Release](https://gitee.com/clealove4396/kyoto-focus-LMG/releases/tag/v0.3.0)

一款 Windows 桌面上的轻量专注养成程序。选一株京都的树苗，设一个时长目标，树苗会随时间分阶段长大；完成后收进自己的森林。

京都专注轻机枪不会锁定、关闭或遮挡其他应用。黑名单只在你开始专注后检查前台进程：名单里的应用来到前台，本次专注才会判定中断。

![京都专注轻机枪首页](docs/screenshots/home.png)

![中树阶段](docs/screenshots/medium.png)

![成树阶段](docs/screenshots/mature.png)

![京都树木图鉴](docs/screenshots/guide.png)

![完成一株树](docs/screenshots/outcome.png)

## 功能

- 32 种京都常见或典型的树木，包含日文名、中文名、学名、季节、京都常见地点和简短图鉴介绍。
- 常木、良木、名木、神木四档，分别要求目标至少 15、30、60、120 分钟。
- 25、45、90、180 分钟快捷目标，以及 5 到 240 分钟的自定义目标。
- 每棵树都有树苗、中树、成树三套可见形态；树苗和中树按阔叶、红叶、金黄、常绿、针叶、花木分组。
- 进度达到 38% 时进入中树，78% 时进入成树，场外预览默认显示树苗。
- 会话期间可最小化到托盘，计时继续；可固定一株透明桌面小树，双击回到主窗。
- 黑名单只做前台检测，不做白名单，不拦截、不结束应用。
- 系统休眠会中断；连续无操作时间达到设置阈值也会中断，默认 15 分钟。
- 完成、中断、主动放弃都会写入本地森林记录；断网也能用。
- 本地 JSON 保存，记录位置：`%APPDATA%\KyotoFocusLMG`。
- 字体随程序分发：标题使用 `Noto Serif CJK SC`，正文使用 `Noto Sans CJK SC`，两者均为 SIL OFL 1.1。

## 运行

```powershell
dotnet run --project src/KyotoFocusLMG/KyotoFocusLMG.csproj
```

构建产物位于 `src/KyotoFocusLMG/bin/Debug/net8.0-windows/kyoto-focus-LMG.exe`。

发布便携版：

```powershell
dotnet publish src/KyotoFocusLMG/KyotoFocusLMG.csproj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o publish/kyoto-focus-LMG
```

目标机器需要安装 .NET 8 Desktop Runtime。

## 使用方式

1. 在首页选择一株树，填写可选的目标名称，再选择目标时长。
2. 点击“种下这一株”开始专注。切换应用、最小化窗口都不会影响计时。
3. 关闭主窗口只会收进托盘。要彻底退出，请在托盘菜单中选择“退出”。
4. 在“设定”中添加黑名单进程名，或直接从当前运行的应用中选择。
5. 专注期间，只要黑名单应用进入前台，本次专注立即中断，但京都专注轻机枪不会对它做任何操作。
6. 在首页或设定中开启“固定到桌面”，即可把当前树苗和剩余时间留在桌面一角。

## 中断判定

- 系统进入休眠：中断。
- 会话中电脑连续无操作达到阈值：中断，默认是 15 分钟，可在设置中改为 10、30 分钟或仅检测休眠。
- 黑名单应用在会话期间进入前台：中断。程序不检查窗口标题，也不记录你打开了什么内容。
- 直接退出程序：如果会话仍在进行，程序会先确认，然后判定中断。
- 程序被强制关闭或电脑休眠超过 90 秒：下次启动时会按心跳时间判定中断。

## 项目结构

```text
src/KyotoFocusLMG/
  Assets/Data/trees.json          32 种树与图鉴文案
  Assets/Generated/               PixelLab 生成的树木与界面素材
  Models/                         状态、会话、记录
  Services/                       持久化、前台检测、空闲检测、计时引擎
  ViewModels/                     页面状态与统计
  Views/                          首页、图鉴、森林、设置与弹窗
  MainWindow.xaml                 主窗与托盘联动
```

## 素材

树木、生长阶段和界面素材使用 PixelLab 生成。成树提示词保存在 `trees.json` 的 `visual` 字段中，树苗/中树提示词保存在 `tools/generate-growth-assets.ps1` 中。

需要重新生成时，把 PixelLab API Key 写入 `.secrets/pixellab_api_key.txt`，再运行：

```powershell
powershell -ExecutionPolicy Bypass -File tools/generate-assets.ps1
powershell -ExecutionPolicy Bypass -File tools/generate-growth-assets.ps1
```

已有文件会跳过；加 `-Force` 可全部重新生成。`.secrets` 已加入 `.gitignore`，不要把密钥提交到仓库。

## 字体与许可证

- 界面字体：`Noto Serif CJK SC`、`Noto Sans CJK SC`。字体文件位于 `src/KyotoFocusLMG/Assets/Fonts`，随程序分发，使用 SIL Open Font License 1.1。
- 源代码：MIT，见 `LICENSE`。
- 像素素材与截图：CC BY 4.0，见 `ASSETS.md`；完整文本在 `LICENSES/CC-BY-4.0.txt`。
- 第三方说明：见 `THIRD_PARTY_NOTICES.md`；字体许可证见 `LICENSES/OFL-1.1.txt`。
- 开源检查记录：见 `docs/OPEN_SOURCE_AUDIT.md`；本地和 CI 可运行 `tools/check-open-source.ps1`。

## 当前边界

- 首个版本只做 Windows 单机版。
- 黑名单按进程名匹配，不区分同一进程名的多个实例。
- 没有账号、云同步、商店、排行榜和社交功能。
- 主动放弃或中断的树不会计入“成树”收藏，但会保留在森林记录中。

## 实际验证

- 启动、切页、图鉴检索、树苗选择和树苗详情弹窗。
- 25 分钟会话启动、托盘计时、桌面固定小窗。
- 黑名单应用进入前台后立即中断，并正确写入中断原因。
- 通过带进行中会话的状态重启，恢复剩余时间并在目标到达时成树、写入森林。
