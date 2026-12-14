# MatrixWall

**Animated Matrix wallpaper for Windows 10 and 11, with a nerdy gamer twist.** Digital rain falls behind your desktop icons, joined by falling words, ASCII art that decodes in and dissolves, flash words, neon glow and glitches. The same themes work as your screensaver and as your lock and sign-in screen picture. It uses about **0.5% CPU**, and draws nothing at all while a game or a maximized window hides the desktop.

Written entirely in Rust. One small program, no runtime to install.

![Home](docs/screenshots/home.png)

## Download

Get the latest version from **[Releases](https://github.com/OrionVW42/MatrixWall/releases/latest)**:

| File | What it is |
|---|---|
| `MatrixWall.exe` | **Standalone.** Double-click and go. Nothing gets installed. |
| `MatrixWall-Setup.exe` | **Installer.** Installs for your Windows account only (no admin prompt). You choose: Desktop and Start menu shortcuts, Start with Windows, turn the wallpaper on now, use as screensaver; then Finish. Remove it any time from Settings > Apps. Silent install with the default options: `MatrixWall-Setup.exe /S` |

MatrixWall **updates itself**: when it opens (or from Help > Check for updates) it looks at this repository's Releases, downloads a newer version in the background, checks it against the published SHA-256 fingerprint, and swaps it in when you press *Restart to update*. You can turn the automatic check off in Help.

> The exe isn't code-signed, so Windows SmartScreen may warn the first time: click **More info → Run anyway**. Some antivirus programs (including Windows Defender's machine-learning scan) can flag a brand-new unsigned program that draws behind the desktop as suspicious. That's a false positive; the full source is here. MatrixWall starts no helper programs, sends nothing anywhere, and only downloads its own updates from this repository's Releases.

## Themes

Ready to go: **Classic Matrix**, **Nerd Gamer**, **Cyberpunk**, **Synthwave**, **Toxic Waste**, **Blood Rain**, **Ice Storm**, **Neon Party**, **Rainbow Chaos** and **My Custom**. Make as many of your own as you like, or press **Random theme**.

![Themes](docs/screenshots/themes.png)

## The editor

Everything you change shows up straight away in the live preview, and on your desktop if the wallpaper is running.

- **Colours:** six colour modes: single colour, rainbow, a random neon colour per column, neon cycle, a two-colour gradient, or your own palette. Neon swatches for the rain, the leading glyph and the background, plus separate colours for falling words, ASCII art and flash words.
- **Randomize:** colours, effects or everything with one click (and Undo). **Auto-shuffle** gives the theme new random colours and effects every few minutes.
- **Rain:** speed, density, text size, trail length, brightness, frames per second, 3D depth layers, the font, and which characters fall (katakana, hex, binary, Greek, maths, blocks, runes, code symbols).
- **Words:** built-in gamer, Hitchhiker's Guide and programmer words (plus generated loot, hex and maths lines), big flash words, and **your own words and sentences**: type one and press Enter. Click a word and press X to remove it. Words fall vertically, sink, or slide sideways at random speeds.
- **ASCII art:** built-in art, and **your own**: paste it and press Enter. Each saved piece becomes a small square you can switch on or off. Art comes in with a random effect (decode, typewriter, wipe, rain in, fade, grow), sometimes tilted or turned sideways, and leaves with another (dissolve, melt, explode, wipe, glitch, flicker).
- **Effects:** neon glow, pulse, glitch bursts, CRT scanlines, sparkles.

![Editor](docs/screenshots/editor.png)

## Where it shows

- **Desktop:** *Animated* moves behind your icons. *Still picture* sets one frame as a normal wallpaper, with nothing left running.
- **Screensaver:** any theme, any delay, optionally asking for sign-in when it ends.
- **Lock and sign-in screen:** Windows only allows a still picture there, so MatrixWall draws one frame of the theme. The sign-in screen shows the same picture.

Each place can use its own theme, or all the same one.

![Nerd Gamer](docs/screenshots/wall-nerd-gamer.png)
![Cyberpunk](docs/screenshots/wall-cyberpunk.png)
![Neon Party](docs/screenshots/wall-neon-party.png)

## Light on your PC

- The rain is drawn by the graphics card (Direct2D), 20 frames a second by default; you can go lower.
- It stops drawing completely while a fullscreen game or video, or a maximized window, hides the desktop.
- Every piece of text is laid out once and cached, so a frame costs the processor very little.

## How it gets behind the icons

On Windows 11 24H2 and newer, the desktop icons live inside Explorer's `Progman` window, which has no drawing surface of its own. MatrixWall asks Explorer for the wallpaper layer (message `0x052C`), creates its window directly as a layered child of `Progman` just below the icons, and pushes Explorer's own wallpaper window to the bottom, as Microsoft describes for that layout. Older Windows versions use the classic `WorkerW` window. If Explorer restarts, MatrixWall waits for the new desktop and comes back by itself.

## Build from source

Needs only the Rust toolchain ([rustup](https://rustup.rs)); no Visual Studio:

```
rustup target add x86_64-pc-windows-gnullvm
cargo ship
```

`cargo ship` builds `dist\MatrixWall.exe`, `dist\MatrixWall-Setup.exe` and `dist\matrixwall-update.json` (version + SHA-256 for the updater), stamps the icon and version info into both exes, refuses to finish if the builder's user name or home folder ended up inside them, and copies them to a `MatrixWall` folder on your Desktop.

Other modes of `MatrixWall.exe`:

- `--wallpaper`: run the animated wallpaper.
- `--window "<theme>"`: a big preview window for a theme.
- `--still "<theme>" <file.png> [width height]`: save a picture of a theme.
- `/s`, `/p <hwnd>`, `/c`: the Windows screensaver modes.

## License

MIT
