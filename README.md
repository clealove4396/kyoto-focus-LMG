# kyoto-focus-LMG · 京都专注轻机枪

- GitHub：<https://github.com/clealove4396/kyoto-focus-LMG>
- Gitee：<https://gitee.com/clealove4396/kyoto-focus-LMG>
- 当前版本：**0.4.0 · Rust 重写版**

一款 Windows 桌面上的轻量专注养成程序。选一株京都的树苗，设一个时长目标，树苗会随时间分阶段长大；完成后收进自己的森林。

京都专注轻机枪不会锁定、关闭或遮挡其他应用。黑名单只在你开始专注后检查前台进程：名单里的应用来到前台，本次专注才会判定中断。

> v0.4 把原来的 C# / WPF 实现完整重写为 Rust（egui + eframe）。不再需要 .NET 运行时，字体、树木图鉴与全部界面素材都编译进单个可执行文件。原 C# 版本保留在 Git 历史中。

![京都专注轻机枪首页](docs/screenshots/home.png)

![中树阶段](docs/screenshots/medium.png)

![成树阶段](docs/screenshots/mature.png)

![京都树木图鉴](docs/screenshots/guide.png)

![完成一株树](docs/screenshots/outcome.png)

![设定](docs/screenshots/settings.png)

## 功能

- 32 种京都常见或典型的树木：日文名、假名、中文名、学名、季节、京都常见地点和图鉴介绍。
- 常木、良木、名木、神木四档，分别要求目标至少 15、30、60、120 分钟。
- 25、45、90、180 分钟快捷目标，以及 5 到 240 分钟的自定义目标（滑杆按 5 分钟步进）。
- 每棵树都有树苗、中树、成树三套形态；树苗和中树按阔叶、红叶、金黄、常绿、针叶、花木分组。
- 进度达到 38% 进入中树，78% 进入成树；场外预览默认显示树苗。
- 会话期间可最小化/关闭到系统托盘，计时继续；可固定一株桌面小树，双击回到主窗，右键可切换置顶或取消固定。
- 黑名单只做前台检测，不做白名单，不拦截、不结束应用。
- 系统休眠/唤醒会中断专注（监听 `WM_POWERBROADCAST`）；连续无操作达到设置阈值也会中断，默认 15 分钟。
- 完成、中断、主动放弃都会写入本地森林记录；断网也能用。
- 本地 JSON 保存，记录位置：`%APPDATA%\KyotoFocusLMG`。
- 字体随程序分发：标题使用 `Noto Serif CJK SC`，正文使用 `Noto Sans CJK SC`，均为 SIL OFL 1.1。

## 运行与构建

需要 **Windows 10/11** 与 Rust 稳定版工具链（建议 1.80 及以上）。

```powershell
# 直接运行（调试构建）
cargo run

# 运行全部单元测试 / 界面集成测试
cargo test

# 发布构建
cargo build --release --locked
```

产物在 `target\release\kyoto-focus-LMG.exe`，是自带字体与素材的单文件程序，不需要 .NET 运行时。

- 默认的 MSVC 工具链需要安装“使用 C++ 的桌面开发”组件（含 MSVC 链接器与 Windows SDK）。
- 如果机器上没有 Windows SDK，也可以用 GNU 工具链构建：

  ```powershell
  rustup toolchain install stable-x86_64-pc-windows-gnu
  cargo +stable-x86_64-pc-windows-gnu build --release --locked
  ```

GitHub Actions（`.github/workflows/build.yml`）在 `windows-latest` 上执行开源卫生检查、`cargo test --locked` 与 Release 构建。

## 使用方式

1. 在首页选择一株树，填写可选的目标名称，再选择目标时长。
2. 点击“种下这一株”开始专注。切换应用、最小化窗口都不会影响计时。
3. 关闭主窗口只会收进托盘。要彻底退出，请在托盘右键菜单（或桌面小树的右键菜单）中选择“退出”。
4. 在“设定”中添加黑名单进程名，或直接从当前运行的应用中选择。
5. 专注期间，只要黑名单应用进入前台，本次专注立即中断；京都专注轻机枪不会对它做任何操作。
6. 在首页或设定中开启“固定到桌面”，即可把当前树苗和剩余时间留在桌面一角；桌面小树可拖动、可置顶、双击回到主窗。

## 中断判定

- 系统进入休眠/挂起后恢复：中断（通过隐藏消息窗口接收系统电源广播，短休眠也会中断）。
- 会话中电脑连续无操作达到阈值：中断，默认 15 分钟，可在设置中改为 10、30 分钟或仅检测休眠。
- 黑名单应用在会话期间进入前台：中断。程序不检查窗口标题，也不记录你打开了什么内容。
- 直接退出程序：如果会话仍在进行，会先确认，然后判定中断。
- 程序被强制关闭、卡死或长时间未运行时：通过心跳和 20 秒 tick 间隔兜底，下次启动时判定中断。
- 系统墙钟被手调回退不会让计时检查卡住；前跳超过 20 秒仍按原版逻辑视作长时间暂停。

## 本地数据与兼容性

- 路径：`%APPDATA%\KyotoFocusLMG\state.json`。
- 与 C# 版共用同一份 JSON 结构（PascalCase 字段、字符串枚举、RFC 3339 时间），首次启动会读取原有数据。
- 没有现成状态时，会尝试从旧产品名目录 `%APPDATA%\TokyoFocusLMG\state.json` 迁移。
- 读取时大小写不敏感，能容忍 `Settings`/`Records` 为 `null`、记录缺字段或列表中出现 `null`。
- 损坏的状态文件会备份为 `state.json.broken-yyyyMMdd-HHmmss`，随后以默认状态启动。
- 未定位过桌面小树时，不写出 `DesktopTreeLeft` / `DesktopTreeTop`，原版 C# 程序再次打开时仍使用自己的 `NaN` 默认值，不会因 `null` 整份状态回退。
- 写入采用“临时文件 + 原子重命名”。

## 从 C# 到 Rust

- **界面**：egui / eframe 0.29（Glow/OpenGL 渲染，无额外图形运行时依赖），自定义绘制保留原版的墨绿、朱红、米纸、金褐色视觉与排版。
- **托盘**：`tray-icon` + `muda`；右键菜单、左键双击打开主窗。
- **Windows 能力**：`platform.rs` 直接调用 user32/kernel32/gdi32/dwmapi：单实例互斥体、前台窗口进程名、可见窗口枚举、空闲时间、虚拟屏幕、工作区、电源广播监听。
- **计时引擎**：纯 Rust、可单元测试；注入平台抽象与时间。
- **界面集成测试**：用 `egui::Context::run` 在无窗口环境下驱动真实的点击、键盘、弹窗与状态机。
- **资源**：树木图鉴、树木/生长/界面 PNG 与 Noto 字体全部编译进二进制，运行时不依赖工作目录。

## 项目结构

```text
Cargo.toml / Cargo.lock        Rust 工程与依赖锁定
src/
  main.rs                      入口：单实例、窗口尺寸、电源监听、eframe 启动
  app.rs                       KyotoApp：页面、弹窗、托盘/桌面树协调、界面集成测试
  ui.rs                        主题色、字体与自绘控件（按钮/开关/滑杆/进度条/渐变）
  engine.rs                    专注计时引擎（开始/暂停规则/中断/结束/恢复）
  model.rs                     AppState / Settings / Session / Record / TreeSpecies 与统计
  store.rs                     本地 JSON 持久化、兼容读取、损坏备份
  catalog.rs                   内嵌 32 种树图鉴加载
  assets.rs                    内嵌图片/数据/字体与纹理缓存
  platform.rs                  Win32 绑定与平台能力实现
  tray.rs                      系统托盘图标与菜单
assets/
  data/trees.json              32 种树与图鉴文案
  generated/                   PixelLab 生成的树木、生长阶段与界面素材
  fonts/                       Noto Sans/Serif CJK SC（OFL 1.1）
docs/                          截图与开源审计
tools/                         素材生成脚本与开源卫生检查
LICENSES/                      OFL-1.1 与 CC-BY-4.0 全文
```

## 测试

`cargo test` 共 41 个测试，全部离线运行：

- 计时引擎：开始/重复开始、节流、进度与完成、20 秒 tick 间隔、电源恢复事件、墙钟回退、心跳、过期恢复、黑名单（大小写/补 `.exe`/禁用）、空闲阈值、主动放弃、退出中断、参数钳制。
- 存储：默认值、读写往返、数值钳制、损坏备份、旧目录迁移、省略未设置的桌面位置、大小写不敏感与 `null`/缺字段容错。
- 模型：时间格式、档位与最低分钟、生长分组、银行家舍入、`hex_color` 安全回退。
- 界面集成（无头 egui）：点击“种下这一株”、侧栏切页、图鉴卡片弹窗、选树弹窗换树、设置页添加黑名单、完成会话弹出结果、主动放弃确认、过期会话恢复中断。

调试构建还提供仅用于截图走查的环境变量入口（`KYOTO_TEST_PAGE` / `KYOTO_TEST_MODAL` / `KYOTO_TEST_ACTIVE`），Release 构建不会读取它们。

## 当前边界

- 只做 Windows 单机版；没有账号、云同步、商店、排行榜和社交功能。
- 黑名单按进程名匹配，不区分同一进程名的多个实例。
- 主动放弃或中断的树不会计入“成树”收藏，但会保留在森林记录中。
- 桌面小树是**不透明圆角浮窗**（不使用逐像素透明窗口）：在部分显卡/组合器上 Glow/wgpu 的透明窗口会出现黑边或白边，因此改成跨显卡一致的实色卡片，并用 Win32 窗口区域（`SetWindowRgn`）把窗口外轮廓裁成圆角（每 96 DPI 10 px，随窗口 DPI 缩放）。
- 系统通知使用 WinRT Toast（来源可能显示为 Windows PowerShell）；不支持通知时仍会更新托盘提示文字与主窗结果弹窗。
- 多显示器、混合 DPI 环境下桌面小树位置按系统主屏缩放换算；极端混合 DPI 布局可能被拉回主屏右下角。
- 托盘图标创建失败时，关闭主窗会按退出处理，并把进行中的会话记为中断。

## 素材

树木、生长阶段和界面素材使用 PixelLab 生成。成树提示词保存在 `assets/data/trees.json` 的 `visual` 字段中，树苗/中树提示词保存在 `tools/generate-growth-assets.ps1` 中。

需要重新生成时，把 PixelLab API Key 写入 `.secrets/pixellab_api_key.txt`，再运行：

```powershell
powershell -ExecutionPolicy Bypass -File tools/generate-assets.ps1
powershell -ExecutionPolicy Bypass -File tools/generate-growth-assets.ps1
```

已有文件会跳过；加 `-Force` 可全部重新生成。`.secrets` 已加入 `.gitignore`，不要把密钥提交到仓库。

## 字体与许可证

- 界面字体：`Noto Serif CJK SC`、`Noto Sans CJK SC`。字体文件位于 `assets/fonts`，随程序分发，使用 SIL Open Font License 1.1。
- 源代码：MIT，见 `LICENSE`。
- 像素素材与截图：CC BY 4.0，见 `ASSETS.md`；完整文本在 `LICENSES/CC-BY-4.0.txt`。
- 第三方说明：见 `THIRD_PARTY_NOTICES.md`；字体许可证见 `LICENSES/OFL-1.1.txt`。
- 开源检查记录：见 `docs/OPEN_SOURCE_AUDIT.md`；本地和 CI 可运行 `tools/check-open-source.ps1`。
