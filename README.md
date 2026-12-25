<div align="center">

<img src="assets/icon_256.png" width="84" alt="">

# GGScanner

简体中文 · [English](README_EN.md)

**把背包里的装备带进配装工具，不用再一条条抄副词条。**

[下载 Windows 版](https://github.com/Anyrainel/GGScanner/releases/latest) · [原神入口](https://ggartifact.com/download-scanner) · [星穹铁道入口](https://hsr.ggartifact.com/download-scanner)

</div>

想给新角色凑一套装备，公开展示里却只有大家身上穿的那几件？GGScanner 可以把背包里的圣遗物、遗器也一起导出来，让你在网页上慢慢试搭配。

## 两个版本，选一个就好

两个版本都支持《原神》和《崩坏：星穹铁道》。在窗口顶部切换游戏，各自的设置会分开保存。

| 你想做什么 | 下载哪个文件 |
| --- | --- |
| 识别屏幕上的文字、导出背包，或使用管理功能 | **GGScannerOCR.exe** · 通过 OCR 识别画面，不包含抓包功能。 |
| 还想用抓包或持续同步 | **GGScanner.exe** · 保留相同的扫描和管理功能，另含抓包。 |

## 第一次导出

1. 在 Windows 上以管理员身份打开程序，选好游戏，进入**扫描**。《原神》请使用简体中文客户端和 16:9 画面，按提示填写自定义角色名，并清空背包筛选条件。《星穹铁道》支持识别中英文界面文字。
2. 勾选想扫描的内容，确认导出目录。扫描时请不要移动鼠标，想中止可以按鼠标右键。开了 HDR 的话，请在扫描器里勾选游戏使用 HDR 的选项。
3. 扫完先核对数量和警告。识别不清的条目可能被跳过。两款游戏默认只保留最新一次导出，想留作纪念或对比，请把 JSON 文件另存一份。
4. 打开对应网站，在账号面板导入文件。确认账号，再挑几件熟悉的装备核对一下。

| 游戏 | 文件里有什么 | 在哪里用 |
| --- | --- | --- |
| 原神 | 角色、武器、圣遗物，格式为 [GOOD v3](docs/GENSHIN_EXPORT.md)。成就可单独勾选扫描。 | [GGArtifact](https://ggartifact.com) |
| 崩坏：星穹铁道 | 角色、光锥、隧洞遗器和位面饰品，格式为 [HSR-Scanner v4](docs/HSR_EXPORT.md)。抓包还可能包含任务进度。 | [GGStarRail](https://hsr.ggartifact.com) |

**只想试配装？** 导入到这里就够了。管理功能是可选的，可能会改变游戏内的装备穿戴或物品标记。使用前请核对账号、目标和操作清单。导出文件请自己保管。

**Linux**　[实验版 OCR](docs/LINUX.md) 支持 Wine 或 Proton 下的 X11、XWayland 游戏窗口，请使用 SDR。暂不支持原生 Wayland 游戏窗口、抓包和自动更新。

## 一起改进

[告诉我们你遇到了什么](https://github.com/Anyrainel/GGScanner/issues)。说说你做了什么、原本期待什么、实际看到了什么。方便的话，请附上平台和版本。截图请遮住 UID 和昵称，别上传账号文件、Cookie、密钥或原始日志。

**想动手修一修？** 下面这段也可以直接交给编程助手。提交前，请自己看一遍改动。

> 先读 [AGENTS.md](AGENTS.md)，核对最新主分支、本地改动、相关 Issue 和已有 PR，保留进行中的工作。一个 PR 可以解决多个问题。请逐项说明谁会受影响、有什么依据、修好后有什么变化。无关的整理留到下次。
>
> 补一个小型回归测试或虚构示例。若本机无法复现，请说明判断依据，并在同一环境下对比修改前后的启动、相关操作和一项相邻的常用功能。写清测试环境、结果和没能验证的部分。
>
> 用离线样例或回放核对导出格式和现有设置，注明平台和测试的版本。不要启动或操作游戏。把验证结果、剩余风险和可能重叠的工作写进 PR 草稿，交给人复核。发布由维护者负责。

<details>
<summary>命令行、导出格式与本地构建</summary>

直接打开程序会进入图形界面。查看当前版本的完整选项，请运行

~~~powershell
.\GGScannerOCR.exe --help
.\GGScannerOCR.exe star-rail --help
~~~

[扫描设置与出错处理](docs/SCANNER_OPTION_PARITY.md) · [原神管理接口](docs/MANAGER_API.md) · [星铁管理接口](docs/HSR_MANAGER_API.md) · [持续同步](docs/CONTINUOUS_CAPTURE.md)

请安装 Git LFS 和 rustup。仓库的 [Rust 配置](rust-toolchain.toml)指定了工具链。从仓库根目录构建 Windows 版，输出位于 `target/release`。

~~~sh
git lfs pull
cargo build --locked --release -p good_tools_app --bin GGScannerOCR
cargo build --locked --release -p good_tools_app --features capture --bin GGScanner
~~~

离线样例和回放只能验证所覆盖的流程，不能证明当前游戏版本的实机兼容性。

</details>

## 致谢

- [wormtql/yas](https://github.com/wormtql/yas) — 原始项目，提供核心 OCR 扫描框架
- [1803233552/yas](https://github.com/1803233552/yas) — fork 版本，本项目基于此分支开发
- [Andrewthe13th/Inventory_Kamera](https://github.com/Andrewthe13th/Inventory_Kamera) — GOOD 格式扫描器的参考实现

---

玩家自制工具，与 HoYoverse 无隶属关系。
