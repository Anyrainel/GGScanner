## 中文

支持《原神》和《崩坏：星穹铁道》的账号数据导出与装备管理。

### 原神背包扫描

- 修复了 OCR 读取带千位逗号或空格的背包数量时漏掉前面数字的问题。此前可能导致扫描提前结束，或将非空背包识别为空。

### 原神账号识别

- 单次抓包导出和持续同步可携带游戏昵称。未识别到昵称时，仍可通过 UID 同步。
- 分享导出文件前，请检查其中的 UID 和昵称。
- 改进了登录失败时的提示。导出成就时，请在登录后打开游戏内的成就页面。

| 下载版本 | 功能 |
| --- | --- |
| **[GGScanner（推荐）](https://github.com/Anyrainel/GGScanner/releases/latest/download/GGScanner.exe)** | 抓包、OCR 扫描与装备管理 |
| [GGScannerOCR](https://github.com/Anyrainel/GGScanner/releases/latest/download/GGScannerOCR.exe) | OCR 扫描与装备管理，适合不需要抓包的玩家 |

旧版无法自动更新时，可从 [原神站](https://ggartifact.com/download-scanner) 或 [星铁站](https://hsr.ggartifact.com/download-scanner) 重新下载。

非官方社区工具，使用可能存在账号风险，请自行判断。

## English

Export your account data and manage your gear in Genshin Impact and Honkai: Star Rail.

### Genshin Impact inventory scanning

- Fixed an issue where OCR could drop leading digits from inventory counts grouped with commas or spaces. This could stop a scan early or make a nonempty inventory appear empty.

### Genshin Impact account identification

- One-time capture exports and continuous sync can include your in-game nickname. Sync still uses your UID if the nickname is unavailable.
- Check your UID and nickname before sharing an export.
- Improved login error messages. To include achievements, open Achievements in the game after logging in.

| Download | Features |
| --- | --- |
| **[GGScanner (recommended)](https://github.com/Anyrainel/GGScanner/releases/latest/download/GGScanner.exe)** | Packet capture, OCR scanning, and gear management |
| [GGScannerOCR](https://github.com/Anyrainel/GGScanner/releases/latest/download/GGScannerOCR.exe) | OCR scanning and gear management, for players who don't need packet capture |

If an older version cannot auto-update, download a fresh copy from the [Genshin site](https://ggartifact.com/download-scanner) or [Star Rail site](https://hsr.ggartifact.com/download-scanner).

Unofficial community tool. Use may carry account risks. Proceed at your own discretion.
