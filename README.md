<p align="right"><a href="README.de.md"><img src="docs/screenshots/flag-de.svg" height="22" alt="Deutsch" title="Deutsch"></a>&nbsp;<a href="README.md"><img src="docs/screenshots/flag-gb.svg" height="22" alt="English" title="English"></a></p>

# DesktopBubbles – App Folders for Windows 11

**iPhone-style folders for Windows. In the Liquid Glass style of iOS 27.**

<p align="center"><img src="docs/badges/windows.svg" alt="Windows 11"> <a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest"><img src="docs/badges/version.svg" alt="Version 26.12.30"></a> <a href="LICENSE"><img src="docs/badges/license.svg" alt="License MIT"></a> <img src="docs/badges/no-admin.svg" alt="no admin rights"> <a href="https://github.com/Hendrik4K/DesktopBubbles/actions/workflows/windows.yml"><img src="https://github.com/Hendrik4K/DesktopBubbles/actions/workflows/windows.yml/badge.svg?branch=main" alt="CI"></a></p>

<p align="center"><img src="docs/screenshots/desktopbubbles-demo.webp" width="820" alt="Demo: dragging the Photoshop shortcut into a bubble, opening the folder, swapping icons and closing it again"></p>

Folders like on your phone, just for your PC. Pack all your launchers or creative apps into one bubble: a click opens it, you pick the app, and once your mouse leaves, it can close by itself. Liquid Glass, matte or frosted background, intensity, size, name on or off: your choice.

<p align="center"><a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest/download/DesktopBubbles-win-x64.zip"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/badges/download-portable-dark.svg"><img src="docs/badges/download-portable.svg" height="64" alt="Portable ZIP – no installer needed"></picture></a>&nbsp;<a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest/download/DesktopBubbles-Setup.exe"><img src="docs/badges/download-windows.svg" height="64" alt="Download for Windows 11"></a></p>

<table>
  <tr>
    <th>Before → After</th>
    <th>Bubbles &amp; settings</th>
  </tr>
  <tr>
    <td width="34%" valign="middle"><img src="docs/screenshots/desktopbubbles-before-after.gif" width="100%" alt="Tidying the desktop: seven separate game launchers end up in one compact app folder that shows its shortcuts with a click"></td>
    <td width="66%" valign="middle"><img src="docs/screenshots/desktopbubbles-desktop-settings.png" width="100%" alt="Two transparent desktop folders next to the settings window with the group list and sliders for transparency, size and rounded corners"></td>
  </tr>
</table>

<details>
<summary><b>🚀 Quick start</b></summary>

1. Click **Download for Windows 11** at the top and run the installer. It installs for your account only, needs no admin rights and no other software. If Windows SmartScreen says "Windows protected your PC": **More info → Run anyway** (the installer is not code-signed).
2. Start **DesktopBubbles** from Windows Search and create a bubble with **New**.
3. Drag shortcuts from your desktop onto the bubble.
4. Click the bubble, pick an app. Done.

**Laid-back type?** Then just hand this prompt to your AI agent (e.g. Claude Code or Codex on your PC). It checks what's already there, fetches the installer, verifies the checksum and asks you before every change.

```text
Help me install DesktopBubbles (github.com/Hendrik4K/DesktopBubbles) on this Windows PC.
Check first and ask me before every change:
1. Is this Windows 11 64-bit? Is DesktopBubbles already installed, or is a portable version running?
2. Download the latest installer (DesktopBubbles-Setup-*.exe) from the GitHub releases, compare its SHA256 with the .sha256 file next to it and only run it after my OK. It needs no admin rights.
3. If version 26.12.05 or older is running, tell me to quit it from the tray icon first; newer versions are closed and restarted by the installer itself. My bubbles are kept.
4. Don't move, copy or delete any shortcuts on my desktop; I'll drag them in myself.
5. At the end, tell me how to start DesktopBubbles, create a bubble and drag shortcuts into it.
```

The app then waits in the notification area; a click on the soap-bubble icon opens the settings. **Tray → Quit** quits it completely. Rather not install? Click **Portable ZIP** at the top and extract it into a writable folder and start `DesktopBubbles.exe`.

The app speaks German and English: switch with the language toggle in the settings.

**Build it yourself (for tinkerers):** Windows 11 x64, PowerShell 7, Rust with the `stable-x86_64-pc-windows-gnullvm` toolchain and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) (UCRT, x86_64) in your `PATH`.

```powershell
.\Build.ps1
.\tools\Get-InnoSetup.ps1
.\tools\Build-Installer.ps1 -Payload .\artifacts\DesktopBubbles-win-x64
```

`Build.ps1` runs the tests, builds the portable output and packs it as a ZIP with a SHA-256 checksum. More in [Structure and development](docs/DEVELOPMENT.md), [Test status](docs/TESTS.md) and [Release](docs/RELEASE.md) (German).

</details>

<details open>
<summary><b>💡 What it does</b></summary>

- **Works like on your phone**<br>Click the bubble, pick the app, done. Group shortcuts, programs, folders, web links and Store apps by gaming, work, creative or whatever you like. The programs themselves stay where they are.
- **Styles: Liquid Glass, Matte, Clear or Frosted**<br>Liquid Glass bends the real background at the edges like a lens, with adjustable strength. Frosted blurs it softly. The icons always stay sharp.
- **Customizable folders**<br>Hold until everything wiggles, then swap icons. Folders spring open out of the preview. A color per bubble or one for all (color wheel, HEX, eyedropper), one size for all or one per bubble, transparency up to 100 percent, name on or off, light, dark or like Windows. The settings show everything live on your own wallpaper, and a chain links bubble and folder when both should look alike.
- **Pages**<br>When the icons don't fit on one page, the folder gets more, with dots like on your phone. Turn pages by swiping, with the mouse wheel or the arrow keys. You set how many pages a bubble may fill.
- **Automation**<br>Leave the folder and after a set number of seconds it shuts behind you like a door. If a program update puts its shortcut back on the desktop, it moves back into its bubble by itself.
- **Drag & drop**<br>Into a bubble, out onto the desktop, over into another bubble.
- **Language**<br>German and English, switched with one click in the settings.
- **Unobtrusive**<br>No account, no telemetry, no admin rights, quiet in the notification area. Curious what the app costs? Start the measurement bar for CPU and RAM.

<ins>Why it exists:</ins> My desktop was full of launchers, and there was no simple phone-style folder solution for Windows. So I built one and am sharing it with everyone.

</details>

<details>
<summary><b>📷 More pictures</b></summary>

<!-- Room for more GIFs: linking and separating with the chain, color picker with eyedropper, language toggle, measurement bar -->
<p align="center"><img src="docs/screenshots/desktopbubbles-liquid-glass-desktop.webp" width="820" alt="DesktopBubbles with Liquid Glass on a Windows 11 desktop: glass app folders with game launchers and Adobe apps, next to the settings window"></p>

</details>

<details>
<summary><b>🖱️ How to use</b></summary>

| Action | How |
| --- | --- |
| Open / close | Click the preview; Esc or a click outside closes right away |
| Turn pages (two or more) | Hold and swipe left or right, even on top of an icon; mouse wheel, left / right arrow key or a click on a dot |
| Move a bubble | Drag the closed preview |
| Add items | Drag & drop, or right-click the preview → Add |
| Swap places | Hold an icon ½ second until everything wiggles, then drop it on another icon; waiting at the left or right edge turns the page |
| Into another bubble | Drag straight onto the other bubble without holding first |
| Back to the desktop | Drag the icon out, or right-click → Back to desktop |
| Dragging out with several pages | Start upward or downward, then go in any direction; or drag sideways well past the folder |
| More room | Settings → Folder → Extra pages (default 3, so 36 icons with three columns) |
| Remove from the group only | Right-click the icon → Remove from group (works with a broken target too) |
| Find a bubble | In the settings, right-click the bubble in the strip at the bottom → Find on desktop |
| Change the look | In the settings, click bubble, folder or window in the preview; its controls are below |
| Set bubble and folder together | Click the chain between them; another click separates them |
| Keyboard | Tab / Shift+Tab and up / down select, left / right turn the page (with one page: select), Enter / Space starts; Ctrl+N creates a bubble, F2 renames the one selected in the strip at the bottom |

Personal desktop shortcuts are first copied and verified, then the app removes the original from the desktop. To only copy, turn off **Settings → Startup & desktop → Remove desktop originals after adopting them**. Programs, files and folders are never moved. When returning an item, the new shortcut appears on the desktop first, only then does the entry disappear. Details: [Shortcuts and returning them](docs/SHORTCUTS.md) (German).

</details>

<details>
<summary><b>🧰 Requirements, data and updates</b></summary>

**Requirements:** Windows 11 x64. The app needs nothing else.

**Your data** lives in `%LOCALAPPDATA%\Programs\DesktopBubbles\data` for the installed version. **Settings → Data → Open data folder** always shows the folder actually in use. There you can also export and import backups (`.bubbles`) and save a local diagnostics report. Putting all shortcuts back on the desktop is under **Settings → Startup & desktop**.

**Updates:** Just run the new installer. It closes a running DesktopBubbles cleanly and starts it again afterwards (version 26.12.05 and older still need **Tray → Quit** first). Your bubbles are kept; the installer backs them up first. When you switch from version 26.12.05.3 or older, its program files go to the recycle bin because the app no longer needs them. There is no automatic update install, but the tray menu can check for new versions.

**Uninstalling:** First run **Settings → Startup & desktop → Put shortcuts back on the desktop**, otherwise adopted shortcuts only live in the data folder. Uninstalling then asks **Delete settings too?** With No (preselected) your data stays and a later installation picks up where you left off; with Yes it goes to the recycle bin.

<details>
<summary>🆘 <b>Switching over:</b> portable version, custom data folders and autostart</summary>

The portable version stores its data next to the EXE in `data\` (via `portable.flag`). If that folder is not writable, e.g. under Program Files, it falls back to `%LOCALAPPDATA%\DesktopBubbles\profiles\<id>`. Custom locations work with `--data-dir "D:\My folder"`; `--background` starts without the settings window.

Preview, portable and installed versions can use different data folders, which are never merged automatically. When switching, take over the folder with your newest bubbles completely, or export first and import afterwards. Then turn on **Start with Windows** in exactly the version you want to keep. More: [Switching safely](docs/STARTUP.md), [Installer and data retention](docs/INSTALLER.md) (German).

</details>

</details>

<details>
<summary><b>⚡ Tech and security</b></summary>

**How it works**

- Written in Rust, directly on Windows interfaces (Win32, Direct2D), with no .NET and no browser runtime. Up to version 26.12.05.3 it was C# with WPF. In comparison, the Rust version needs about a quarter of the memory. The bubbles are small windows of their own, owned by the desktop, not Explorer icons. No hooks, no Explorer patches, nothing that sticks on top of everything.
- **Glass effects:** For Liquid Glass and frosted glass, the app captures a small area of the screen behind the folder when it opens and processes it in memory. The spot under its own preview is filled from the desktop picture Windows renders without the bubbles. That way the preview stays visible in screen recordings such as OBS, too. Closed bubbles reflect only this desktop picture; the app renews it only when there is a reason, such as startup or a new wallpaper.
- **Measurement bar:** measures only the app's own process, and only while you let it run. Method: [Performance](docs/PERFORMANCE.md) (German).

**Security and privacy**

- No account, no telemetry, no automatic uploads. Network access only happens when you open a web link or check for updates in the tray.
- Screen areas for the glass effects stay in memory. They are never saved or sent anywhere.
- Installs only into your own user profile, without admin rights. Autostart only on your click, via `HKCU\…\Run`.
- Shortcuts are copied and verified before an original disappears. Name clashes get a new name; on errors everything stays as it was.
- Diagnostics reports stay local. If you attach one to an issue, check it for private paths first.

**Known limits**

- Normal windows may cover the bubbles; the desktop attachment is still considered experimental.
- Multiple monitors with mixed scaling, virtual desktops, cloud and network paths and UAC edge cases are not yet fully tested. Reports are welcome under [Issues](https://github.com/Hendrik4K/DesktopBubbles/issues).

</details>

<details>
<summary><b>🖼️ Pictures and trademarks</b></summary>

The source code is under the [MIT license](LICENSE). The soap-bubble logo, the demo GIFs and the desktop captures are **not** part of it. App icons in the pictures come from the Windows shell; Steam, Epic Games, Adobe, Apple, iOS and other names are trademarks of their owners. DesktopBubbles is a private hobby project and not affiliated with any of these companies. The license texts of the Rust packages used are in the `licenses` folder next to the app. [Branding](assets/README.md), [Changes](CHANGELOG.md) (German).

</details>
