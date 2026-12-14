MATRIXWALL
==========
Animated Matrix / nerd-gamer wallpaper, screensaver and lock screen picture
for Windows 10/11. Written entirely in Rust. One small program.

WHAT'S IN THIS FOLDER
---------------------
MatrixWall.exe        Standalone: run it from anywhere, nothing to install.
MatrixWall-Setup.exe  Installer: asks first, then installs MatrixWall for
                      your account (no admin prompt). You choose desktop and
                      Start menu shortcuts, Start with Windows, wallpaper on
                      now, screensaver; Finish can open MatrixWall. Remove it
                      from Settings > Apps > Installed apps. Silent: /S

HOME
----
- Desktop wallpaper: Off / Animated / Still picture, the theme, Apply.
    Animated moves behind your desktop icons. It draws on the graphics card
    at 20 frames a second (about 0.5% CPU) and draws nothing at all while a
    fullscreen or maximized window hides the desktop.
    Still picture sets one frame as a normal wallpaper: nothing keeps running.
    "Start with Windows" brings the animated wallpaper back after a restart.
- Screensaver: turn on, pick the minutes, Apply. "Try it" shows it now.
- Lock & sign-in screen: Windows only allows a STILL picture there, so this
  draws one frame of the theme. The sign-in screen shows the same picture.
  If Windows refuses, "Force (admin)" sets it machine-wide.
- Each place can have its own theme, or use the same everywhere.

THEMES
------
Ready-made: Classic Matrix, Nerd Gamer, Cyberpunk, Synthwave, Toxic Waste,
Blood Rain, Ice Storm, Neon Party, Rainbow Chaos, My Custom.
"Random theme" makes a brand new random one. Duplicate / delete any theme.

EDITOR (with a live animated preview)
------
Randomize: Colours / Effects / Everything (Undo goes back one step).
Colours:   colour modes Single, Rainbow, Random neon columns, Neon cycle,
           Gradient (top to bottom), My palette (your own colour list).
           Neon swatches for the rain, the leading glyph, the background,
           and separate colours for falling words, ASCII art, flash words.
Rain:      speed, density, text size, trail length, brightness,
           frames per second (lower = even less CPU), 3D depth, font,
           which characters fall (katakana, hex, binary, greek, maths,
           blocks, runes, code symbols).
Words:     built-in nerd words on/off, amount, big flash words, and YOUR
           words: type and press Enter. Click a word and press X (or click
           its x) to remove it. Words fall vertically, drift down, or slide
           sideways at random speeds.
ASCII art: amount, built-in art on/off, random rotation, which entrance
           effects (decode, typewriter, wipe, rain in, fade, grow) and exit
           effects (dissolve, melt, explode, wipe, glitch, flicker) are used.
           YOUR art: paste it and press Enter (Shift+Enter = new line). Each
           saved art becomes a small square: click to turn it on/off, x to
           remove it.
Effects:   neon glow, pulse, glitch bursts, CRT scanlines, sparkles,
           auto-shuffle (new random colours + effects every N minutes).
Changes save by themselves; a running wallpaper updates within a second.

WHERE THINGS GO
---------------
Settings:  %APPDATA%\MatrixWall\config.json
Program:   %LOCALAPPDATA%\Programs\MatrixWall\ (MatrixWall.exe + MatrixWall.scr)

TURN IT OFF / REMOVE IT
-----------------------
Home: Desktop > Off + Apply, untick the screensaver + Apply.
Remove: Settings > Apps > Installed apps > MatrixWall > Uninstall.

HOW IT REACHES THE DESKTOP (for the curious)
--------------------------------------------
On Windows 11 24H2 and newer the desktop icons live inside Explorer's
"Progman" window, which has no drawing surface of its own. MatrixWall asks
Explorer for the wallpaper layer (message 0x052C), then creates its window
directly as a layered child of Progman, just below the icons, as Microsoft
describes for that layout. Older Windows uses the classic WorkerW window.

COMMAND LINE (optional)
-----------------------
MatrixWall.exe --wallpaper            run the animated wallpaper
MatrixWall.exe --window "Nerd Gamer"  big preview window for a theme
MatrixWall.exe --still "Nerd Gamer" out.png [width height]   save a picture
MatrixWall.exe --install / --uninstall
