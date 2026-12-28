# nekodrop-bar

[English](README.md) · **简体中文** · [Русский](README.ru.md) · [Română](README.ro.md)

[WinRust](https://github.com/HuhDept/WinRust) 任务栏上的 [nekodrop](https://github.com/zheznanohana/nekodrop) 按钮，位于状态图标和时钟之间的空隙，并附带一套与任务栏配色一致的 nekodrop 主题。

![任务栏上的按钮：nekodrop 运行中、未运行、鼠标悬停](docs/button.png)

*按钮叠加在真实任务栏截图上（“dock”风格，125 % 缩放）。*

- **醒着或睡着。** nekodrop 运行时小猫明亮并睁着眼，未运行时变暗并闭上眼。
- **单击**打开小面板：带倒计时的“AirDrop 开启 5 分钟”、*打开 nekodrop* 和*发送文件*。把**文件拖到**小猫上即可发送。**右键单击**打开菜单。
- **自己的光晕。** 小猫像任务栏其他部分一样会亮起，时钟和状态图标的光晕会在它前面整齐收住。
- **统一的外观。** 颜色取自当前的 WinRust 风格，包括自定义颜色。*匹配任务栏风格…* 会向 nekodrop 提供用同一配色生成的主题；安装前 nekodrop 会先询问。
- **AirDrop 开启 5 分钟。** 平时在 nekodrop 中关闭 AirDrop，需要时再从面板打开。它会自动关闭，但不会在传输途中关闭。
- **四种语言。** 英语、中文、俄语和罗马尼亚语，跟随 Windows 显示语言。
- **不打扰。** 从不抢占焦点，并随任务栏一起滑动和隐藏。不修改 WinRust 或 nekodrop 的任何文件，也不需要管理员权限。

这是非官方附加程序，与 nekodrop 和 WinRust 没有关联，也未获其认可，并且不包含这两个程序。请只从 nekodrop 的[官方发布页](https://github.com/zheznanohana/nekodrop/releases)获取它：未安装时，按钮会打开该页面。

## 为什么是“AirDrop 开启 5 分钟”

在 nekodrop 的“传文件时才开 AirDrop”模式下，只要附近有 iPhone 打开 AirDrop，不管是谁的，Wi-Fi 网卡都会从 Windows 手中被接管。在酒店或办公室里，您的 Wi-Fi 就会随机断开。“上网和 AirDrop 同时用”模式可以避免这种情况，但并非每块网卡和每个网络都支持。

- 当 nekodrop 中的 AirDrop 已关闭且其服务正在运行时，面板中才会出现该按钮。其他模式是您自己的选择，不会被改动。
- **这几分钟内 Wi-Fi 可能会断开**，AirDrop 关闭后会恢复，通常在一分钟以内。
- 如果按钮在此期间被关闭或崩溃，AirDrop 会在按钮退出时或下次启动时关闭。*随 Windows 启动*可确保重启后也会如此。
- 计时器是用模拟的 nekodrop 服务测试的，尚未在真实网卡上完整运行过 5 分钟。

如果 Wi-Fi 没有恢复，请使用 nekodrop 自带的**开始菜单 → nekodrop - restore Windows Wi-Fi**。

## 构建

需要 Windows 10 或 11、Rust 1.90 或更高版本以及 MSVC 生成工具。

```powershell
cargo build --release
.\target\release\nekodrop-bar.exe
```

| 参数 | |
|---|---|
| `--autostart` / `--autostart off` | 登录时启动（当前用户的任务计划程序条目） |
| `--airdrop` / `--airdrop off` | 开始或结束这 5 分钟，可用于快捷键。按钮必须正在运行 |
| `--theme file.nekotheme` | 将当前 WinRust 风格的主题写入文件 |
| `--offset 8` | 将按钮向左移动，单位为 100 % 缩放下的像素；之后需重新启动按钮 |
| `--quit` | 关闭正在运行的按钮 |

[`themes/winrust-dock.nekotheme`](themes/winrust-dock.nekotheme) 是“dock”风格的主题，可直接拖入 nekodrop 的 **Settings → General**（设置 → 常规）。

要完全移除，请在菜单中关闭*随 Windows 启动*，选择*从任务栏移除*，然后删除 exe。

## 限制

- WinRust 不支持添加按钮，因此这是一个紧贴在任务栏上方的小窗口。它用 WinRust 自己的时钟宽度规则计算位置。如果使用自定义时钟格式或文字大小，请用 `--offset` 校正。
- 垂直任务栏和第二台显示器上没有按钮。Oxid 风格以及显示电源按钮的任务栏在此区域布局不同，未经测试。

## 想法

欢迎提出建议：[提交一个](https://github.com/AgressiveRuiner/nekodrop-bar/issues/new?template=suggestion.yml)。目前的清单：

- 选择 AirDrop 保持开启的时长
- Wi-Fi 恢复时给出提示
- 在面板中显示传输进度
- 在第二台显示器和垂直任务栏上显示按钮

## 致谢

- **[Leveler](https://github.com/AgressiveRuiner/leveler)**，我的另一个项目：弹出菜单、绘图辅助代码、WinRust 配色读取和任务计划程序自启动取自该项目并作了调整。
- **[WinRust](https://github.com/HuhDept/WinRust)**（MIT OR Apache-2.0）：风格配色和时钟布局规则。
- **[nekodrop](https://github.com/zheznanohana/nekodrop)**，作者 zheznanohana 及贡献者（GPL-2.0）：此按钮打开的应用。这里没有使用它的任何代码或图稿；小猫是从零绘制的。

在 Claude Code 的帮助下编写。

## 许可证

[MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE)，任选其一。
