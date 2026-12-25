<div align="center">

<img src="assets/icon_256.png" width="84" alt="">

# GGScanner

English · [简体中文](README.md)

**Bring your inventory to the build planner without typing in every substat.**

[Windows downloads](https://github.com/Anyrainel/GGScanner/releases/latest) · [Genshin Impact](https://ggartifact.com/download-scanner) · [Honkai: Star Rail](https://hsr.ggartifact.com/download-scanner)

</div>

A public showcase only tells part of the story. GGScanner can also bring along the artifacts or Relics sitting in your bag, so you can try a new build without borrowing every piece from another Character.

## Pick one Windows download

Both editions work with both games. Switch games at the top of the window. Each remembers its own settings.

| If you want to… | Choose |
| --- | --- |
| Read the screen, export your inventory and use Manager | **GGScannerOCR.exe** · OCR reads text from the game screen. This edition has no packet capture. |
| Also use Capture or continuous sync | **GGScanner.exe** · Includes the same scanner and Manager, plus packet capture. |

## Your first export

1. Open the app on Windows with administrator privileges. Pick your game and **Scanner**. For Genshin, use the Simplified Chinese client at 16:9, enter custom Character names when prompted and clear inventory filters. Star Rail OCR recognizes Chinese and English labels.
2. Choose what to scan and check the output folder. Leave the mouse alone during scanning. Right-click to stop. If you use HDR, enable **Game uses HDR** in the scanner.
3. Check the totals and warnings. OCR can skip unreadable entries. Both games keep only the latest export by default, so copy the JSON elsewhere if you want a snapshot.
4. Open the matching site and import the file in the account panel. Check the account and a few familiar pieces before confirming.

| Your game | What to look for | Where to use it |
| --- | --- | --- |
| Genshin Impact | Characters, weapons and artifacts in [GOOD v3](docs/GENSHIN_EXPORT.md). Achievements are a separate scan target. | [GGArtifact](https://ggartifact.com) |
| Honkai: Star Rail | Characters, Light Cones, Cavern Relics and Planar Ornaments in [HSR-Scanner v4](docs/HSR_EXPORT.md). A capture can also include Quest progress. | [GGStarRail](https://hsr.ggartifact.com) |

**Just planning builds?** Stop after importing. Manager is optional and can change in-game equipment or item marks. Review the account, targets and proposed changes first. Keep your exports private.

**Linux** · [Experimental OCR builds](docs/LINUX.md) use Wine or Proton game windows on X11 or XWayland with SDR. Native Wayland game windows, packet capture and self-update are unsupported.

## Helping out

[Found something odd?](https://github.com/Anyrainel/GGScanner/issues) Tell us what you tried, what you expected and what happened. Include your platform and version if you know them. Crop UIDs and names out of screenshots. Keep account files, cookies, keys and raw logs private.

**Working on a fix?** You can paste this into a coding agent. Please read the changes yourself before submitting.

> Read [AGENTS.md](AGENTS.md) first. Check current main, local changes, related issues and open PRs. Preserve work in progress. A PR can fix several problems. For each one, show who is affected, how you verified it and what changes for them. Keep unrelated cleanup separate.
>
> Add a small regression test or synthetic example. If you can’t reproduce the original report, explain the evidence and compare startup, the affected task and a nearby everyday task before and after on your system. Record your environment, results and anything you couldn’t check.
>
> Use offline fixtures or replays to check exports and existing settings. Name the edition and platform tested. Never start or control a live game. Summarize evidence, overlap and remaining risks in a PR draft for human review. Leave releases to the maintainer.

<details>
<summary>Command line, export details and local builds</summary>

Launching without arguments opens the window. To see the options supported by your version, run

~~~powershell
.\GGScannerOCR.exe --help
.\GGScannerOCR.exe star-rail --help
~~~

[Scanner settings and errors](docs/SCANNER_OPTION_PARITY.md) · [Genshin Manager](docs/MANAGER_API.md) · [Star Rail Manager](docs/HSR_MANAGER_API.md) · [Continuous sync](docs/CONTINUOUS_CAPTURE.md)

Install Git LFS and rustup. The [toolchain file](rust-toolchain.toml) selects the Rust version. Build from the repository root on Windows. Both outputs go to `target/release`.

~~~sh
git lfs pull
cargo build --locked --release -p good_tools_app --bin GGScannerOCR
cargo build --locked --release -p good_tools_app --features capture --bin GGScanner
~~~

Fixtures and replays only verify the cases they cover. They do not establish compatibility with a live game client.

</details>

## Acknowledgments

- [wormtql/yas](https://github.com/wormtql/yas) — Original project providing the core OCR scanning framework
- [1803233552/yas](https://github.com/1803233552/yas) — Fork that this project is based on
- [Andrewthe13th/Inventory_Kamera](https://github.com/Andrewthe13th/Inventory_Kamera) — Reference implementation for GOOD format scanning

---

Made by fans. Unaffiliated with HoYoverse.
