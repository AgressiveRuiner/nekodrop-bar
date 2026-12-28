# nekodrop-bar

**English** · [简体中文](README.zh-CN.md) · [Русский](README.ru.md) · [Română](README.ro.md)

A [nekodrop](https://github.com/zheznanohana/nekodrop) button for the [WinRust](https://github.com/HuhDept/WinRust) taskbar, in the gap between the status icons and the clock, plus a nekodrop theme in the colours of your bar.

![The button on the bar: nekodrop running, not running, and under the pointer](docs/button.png)

*The button drawn over a capture of a real bar ("dock" style, 125 % scale).*

- **Awake or asleep.** The cat is bright with open eyes while nekodrop runs, and dimmed with closed eyes when it does not.
- **Click** opens a small panel: AirDrop for 5 minutes with a countdown, *Open nekodrop* and *Send files*. **Drop files** on the cat to send them. **Right-click** for the menu.
- **Its own halo.** The cat lights up like the rest of the bar, and the halos of the clock and the status icons end neatly before it.
- **One look.** The colours come from the active WinRust style, custom colours included. *Match the bar's style…* offers nekodrop a theme built from the same palette; nekodrop asks before installing it.
- **AirDrop for 5 minutes.** Keep AirDrop off in nekodrop and switch it on from the panel only when you need it. It switches itself off again, but not in the middle of a transfer.
- **Four languages.** English, Chinese, Russian and Romanian, following the Windows display language.
- **Stays out of the way.** It never takes the focus, and slides and hides together with the bar. No WinRust or nekodrop file is changed, and no administrator rights are needed.

This is an unofficial add-on, not affiliated with or endorsed by nekodrop or WinRust. It contains neither of them. Get nekodrop only from its [official releases](https://github.com/zheznanohana/nekodrop/releases): without it, the button opens that page.

## Why "AirDrop for 5 minutes"

In nekodrop's *AirDrop only when sharing* mode, the Wi-Fi card is taken from Windows whenever an iPhone nearby opens AirDrop, whoever it belongs to. In a hotel or an office your Wi-Fi then drops at random. *Wi-Fi and AirDrop together* avoids that, but not every card and network can do it.

- The button in the panel appears while AirDrop is off in nekodrop and its service is running. Any other mode is your own choice and is left alone.
- **Wi-Fi may drop during these minutes** and comes back after AirDrop is off, usually within a minute.
- If the button is closed or crashes meanwhile, AirDrop is switched off when the button quits or starts the next time. *Start with Windows* makes sure of that after a restart.
- The timer was tested against a stand-in for nekodrop's service, not yet in a full 5-minute session on a real card.

If Wi-Fi does not come back, use nekodrop's own **Start menu → nekodrop - restore Windows Wi-Fi**.

## Build

Needs Windows 10 or 11, Rust 1.90 or newer and the MSVC build tools.

```powershell
cargo build --release
.\target\release\nekodrop-bar.exe
```

| Argument | |
|---|---|
| `--autostart` / `--autostart off` | Start at sign-in (a Task Scheduler entry of the current user) |
| `--airdrop` / `--airdrop off` | Start or end the 5 minutes, for a hotkey. The button has to be running |
| `--theme file.nekotheme` | Write the theme for the active WinRust style to a file |
| `--offset 8` | Move the button to the left, in pixels at 100 % scale; restart it afterwards |
| `--quit` | Close the running button |

[`themes/winrust-dock.nekotheme`](themes/winrust-dock.nekotheme) is the theme for the "dock" style, ready to drop into nekodrop's **Settings → General**.

To remove everything, turn off *Start with Windows* in the menu, choose *Remove from the bar* and delete the exe.

## Limits

- WinRust has no way to add a button, so this is a small window placed right above the bar. It works out the position with WinRust's own rule for the clock width. With a custom clock format or text size, correct it with `--offset`.
- There is no button on a vertical bar or on a second monitor. The Oxid style and a bar that shows power buttons lay out this area differently and are untested.

## Ideas

Suggestions are welcome: [open one](https://github.com/AgressiveRuiner/nekodrop-bar/issues/new?template=suggestion.yml). On the list so far:

- a choice of how long AirDrop stays on
- a notice when Wi-Fi is back
- progress of a transfer in the panel
- a button on the second monitor and on a vertical bar

## Credits

- **[Leveler](https://github.com/AgressiveRuiner/leveler)**, another project of mine: the popup menu, the drawing helpers, the WinRust palette reader and the Task Scheduler autostart were taken from it and adapted.
- **[WinRust](https://github.com/HuhDept/WinRust)** (MIT OR Apache-2.0): the style palettes and the clock layout rule.
- **[nekodrop](https://github.com/zheznanohana/nekodrop)** by zheznanohana and contributors (GPL-2.0): the app this button opens. No code or artwork of it is used here; the cat is drawn from scratch.

Written with the help of Claude Code.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
