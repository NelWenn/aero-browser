<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/aero-logo-dark.svg">
    <img src="assets/brand/aero-logo-light.svg" alt="AERO" width="380">
  </picture>
</p>

<p align="center"><strong>A fast, calm browser for Windows. Native shell in Rust, real Chromium inside.</strong></p>

<p align="center">
  <a href="#install-it">Install</a> &nbsp;&nbsp;
  <a href="#speed">Speed</a> &nbsp;&nbsp;
  <a href="#what-it-does">Features</a> &nbsp;&nbsp;
  <a href="#build-it">Build it</a> &nbsp;&nbsp;
  <a href="docs/BRAND.md">Brand</a> &nbsp;&nbsp;
  <a href="#contributors">Contributors</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.jpg">
    <img src="docs/images/hero-light.jpg" alt="AERO on Windows 11: a tinted translucent window, tabs in a sidebar, and the page floating beside them">
  </picture>
</p>

Browsers like Arc and Dia changed what a browser can feel like on macOS: tabs in a sidebar, spaces for each part of your life, a page that floats instead of being boxed in by toolbars. AERO brings that way of browsing to Windows, and treats speed as part of the design.

The window, sidebar, menus and command bar are drawn natively with Direct2D, with no web framework and no JavaScript. Chromium does the one thing it is best at: showing web pages.

> [!NOTE]
> AERO is in early development. It runs on Windows 11 ARM64; the x64 build compiles and starts under emulation, but has not been tried on an x64 PC yet.

## What it does

| | |
| --- | --- |
| **Spaces** | Separate sets of tabs, groups and favourites. The whole window takes the colour of the space you are in. |
| **Sidebar** | Full, compact or immersive. In immersive mode the page takes the full width: touch the left edge and the sidebar floats in over it. |
| **New tab** | A landscape where each folder of sites has its own place, under a sky that follows the hour. Four to choose from: the coast, the roofs of Paris, the forest of Fontainebleau and the summits. Arrange it on the page itself. It never shows your history: no title, no picture, no search. |
| **Weather and calendar** | Off until you ask. Pick a city and its rain, snow, fog or wind reach the landscape. Paste the private address of a Google, iCloud or Outlook calendar to see what comes next: AERO only reads it, and Windows encrypts the address. The forecast comes from [Open-Meteo](https://open-meteo.com), which receives the city and your IP address. |
| **Favourites** | Not shortcuts but tabs that stay: one click takes you back to the page you were on, and they take no memory until you open them. The one you are on glows in the colour of its site. |
| **Tabs** | Pin, group, fold, and drag them where you want. Everything returns after a restart. |
| **Command bar** | <kbd>Ctrl</kbd>+<kbd>L</kbd> to search, open an address or jump to an open tab. It predicts as you type, and <kbd>Tab</kbd> picks who answers: AERO, your search engine, Google AI or ChatGPT. |
| **Answers** | Ask a question and AERO searches the web, shows its sources and writes the answer from them, each fact numbered. |
| **Page assistant** | A chat beside the page you are reading. Ask for a summary, a detail, or a comparison with something that is not on the page: it looks it up. |
| **Ad and tracker blocking** | On from the start. A blocked script leaves a harmless stand-in so the page keeps working, and one click on the icon before the address shows the count or lets a site through. Cookies from other sites are blocked too. |
| **Dangerous sites** | AERO warns you before opening a site that a public list knows to steal or deceive. The check happens on your PC: the address is sent to no one. No list knows them all. |
| **Private window** | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd>. A second AERO that lives in memory and forgets its history, cookies and sign-ins when you close it. |
| **Cruise and Glide** | Cruise is AERO as designed: animated, translucent, recent tabs back at once. Glide is for when you play: no animation, no transparency, and a tab left for a minute gives its memory back. |
| **Yours** | Accent colour, translucency, film grain, compact or comfortable, light or dark. Everything changes as you touch it. |
| **Your old browser** | Favourites and history come over from Chrome, Edge, Brave, Firefox and Zen in one click, or from an HTML file. |
| **Passwords** | Saved, suggested and filled by AERO, encrypted by Windows for your account and unlocked with Windows Hello. Bring yours in from Apple Passwords or any other manager with a CSV file, and take them out the same way. |
| **Sound** | Music and videos keep playing while you are elsewhere, without decoding the picture. A page that is playing, or where AERO sees text you have started and not sent, is not unloaded. |
| **Search** | Google, DuckDuckGo, Bing, Brave, Ecosia, Qwant, Startpage, Perplexity or Yahoo. |
| **English and French** | AERO follows the language of Windows, or the one you choose. |
| **Downloads** | Pause, resume, cancel, and a file never overwrites another. |
| **Windows 11** | Snap Layouts, translucent backdrop, light and dark themes, and window buttons where you expect them. |

<p align="center">
  <img src="docs/images/command-bar.jpg" alt="The command bar open above the page, in the dark theme" width="49%">
  <img src="docs/images/immersive.jpg" alt="Immersive mode, with the sidebar floating over the page" width="49%">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/new-tab-dark.jpg">
    <img src="docs/images/new-tab-light.jpg" alt="The new tab page over the roofs of Paris, with the time, the search field and a folder of favourite sites" width="99%">
  </picture>
</p>

<p align="center">
  <img src="docs/images/new-tab-forest.jpg" alt="The forest of Fontainebleau in the morning" width="33%">
  <img src="docs/images/new-tab-peaks.jpg" alt="The summits at nightfall" width="33%">
  <img src="docs/images/new-tab-coast.jpg" alt="The coast at sunset" width="33%">
</p>

No photograph and no generated picture: each place is modelled in code, then lit by a ray tracer written for it. The page mixes the light of the hour, the season and the weather as you look at it.

## Install it

Download `AERO-Setup-arm64.exe` or `AERO-Setup-x64.exe` from the [latest release](https://github.com/NelWenn/aero-browser/releases/latest) and open it. AERO installs for your account only and never asks for administrator rights. It speaks French or English, like your Windows.

The installer is not signed yet, so Windows shows a SmartScreen warning the first time: choose "More info", then "Run anyway". Each release lists the SHA-256 of its files.

AERO then looks for updates here, checks what it downloads and installs it when you close the browser. You can choose when, or turn it off, in Settings.

## Answers, and what leaves your PC

Answers are free. The sources need no account. The writing uses your own free [OpenRouter](https://openrouter.ai) account: sign in with Google when you first open AERO, or later, and it is created for you. No card, up to 50 questions a day, adults only.

- **While you type**, your search engine receives what you type to predict the rest. AERO holds back web addresses, emails, long numbers and what looks like a password. You can turn predictions off.
- **When you ask**, your question goes to a web search, [Parallel](https://parallel.ai) or [Exa](https://exa.ai), then with the pages found to OpenRouter and to the company that runs the model, which may keep them and learn from them. A follow-up also carries the question before it, and the model gets your last few exchanges.
- **The page you have open** goes with every question you ask in the page assistant, whatever the question, through OpenRouter to a company that keeps nothing, and never to the web search. Nothing is sent before you ask, and one click leaves the page out.
- **Your key** is encrypted by Windows for your account. Conversations are never written to disk; a tab only remembers its first question.

Google AI and ChatGPT are one click away, on their own sites, for free: they receive your question, with the one before it if it is a follow-up, never the page you have open. When the free models are too busy, AERO tries again, then offers you both. ChatGPT works with or without an account; once you are signed in, it asks you to press <kbd>Enter</kbd> once more.

## Speed

Three choices do most of the work:

- **The next tab is already open.** While you read, AERO prepares a new tab out of sight. Opening one only moves it into place.
- **The shell never waits for the page.** It has its own GPU surface and draws at the pace of your display, even while Chromium is busy.
- **Memory decides how many pages stay awake.** Recent tabs return at once, older ones sleep until you need them.
- **The page always gets all of Chromium.** AERO saves on what it does not load and on the tabs you left, never on the page you are looking at: WebGL, video and animation run the same with or without the blocker, in Cruise and in Glide.
- **Glide gives the rest back.** Fifteen sites opened in a row, then left for a minute with YouTube on screen: 1,626 MB in Cruise, **805 MB** in Glide.

Measured before and after the rendering rewrite, same steps, back to back:

| | Before | After |
| --- | --- | --- |
| New tab on screen | 338–464 ms | **3–7 ms** |
| Back to a recent tab | 352–371 ms | **70–101 ms** |
| Drawing a frame while the sidebar slides (median) | 15.0 ms | **1.4 ms** |
| Time between animated frames (median) | 17 ms | **8–9 ms** |
| First page after launch | 1,266–1,448 ms | **1,023–1,222 ms** |
| Private memory, six tabs | **349 MB** | 469 MB |

One machine, Windows 11 ARM64 at 120 Hz, no dedicated graphics card. The last row is the price of keeping tabs ready. Method and details are in [ADR-020](docs/DECISIONS.md).

## How it is built

```
AERO.exe          Chromium's sandboxed launcher
└─ AERO.dll       Rust
   ├─ app/        what the browser knows: spaces, tabs, history. Pure and tested.
   ├─ shield.rs   what to block, and what to put in its place. Pure and tested.
   ├─ ui/         geometry, colour, motion and drawing
   ├─ window/     Win32 windows, keyboard, mouse, accessibility
   ├─ engine/     Chromium, through CEF
   ├─ ai/         questions, sources and answers. Pure and tested.
   ├─ pages/      aero:// pages, plain HTML
   ├─ import/     favourites and history from other browsers
   ├─ vault/      passwords
   ├─ update/     new versions, from GitHub
   └─ setup/      the installer, a program of its own
```

Every click, key and page event goes through one function that takes an event and returns effects. It knows nothing about Windows or Chromium, so the behaviour of the browser is tested without opening a window.

Built with Rust 2024, [CEF](https://github.com/chromiumembedded/cef) 158 through [cef-rs](https://github.com/tauri-apps/cef-rs), Direct2D, DirectWrite and DirectComposition. Blocking uses Brave's [adblock-rust](https://github.com/brave/adblock-rust). The Chromium sandbox is on by default.

## Build it

You need Windows 11 and several GB of free space for the tools. In PowerShell, from the project folder:

```powershell
# Check what is missing, then install it (Rust, Git, Visual Studio Build Tools, LLVM)
powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1
powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1 -Install

# Build and package, in a new terminal
powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1 -Profile release
powershell -ExecutionPolicy Bypass -File scripts\win\build-x64.ps1 -Profile release

# Install locally and start (ARM64)
powershell -ExecutionPolicy Bypass -File scripts\win\run-arm64.ps1
```

On x64, start `LANCER-AERO.cmd` from `dist\windows-x64\AERO-Windows-x64`. The tests that need neither Windows nor Chromium run anywhere:

```bash
cargo test --bin aero-setup
```

## Shortcuts

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | Command bar |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd> | Page assistant |
| <kbd>Ctrl</kbd>+<kbd>T</kbd>, <kbd>Ctrl</kbd>+<kbd>W</kbd> | New tab, close tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | Private window |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | Reopen the last closed tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> | Sidebar: full, compact, immersive |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> | Cruise or Glide |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> to <kbd>8</kbd>, <kbd>9</kbd> | Go to a favourite, then a tab, in sidebar order; go to the last one |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Add to favourites |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> | Copy the page address |
| <kbd>F11</kbd> | Full screen |

## What comes next

- Trials on an x64 PC, on several displays and at 125 and 150 % scaling
- Narrator and high contrast
- A signed installer

## Documentation

The brand guide is in English. The technical documents are in French.

- [Brand](docs/BRAND.md): logo, colour, type, motion and voice
- [Architecture](docs/ARCHITECTURE.md): modules, tab life cycle, security
- [Decisions](docs/DECISIONS.md): what was chosen, why, and what was measured
- [Building](docs/BUILD_WINDOWS.md) and [testing](docs/TEST_WINDOWS.md) on Windows
- [Progress](docs/SUIVI.md): what is done and what is left

## Contributors

- [**NelWenn**](https://github.com/NelWenn): creator, product and design direction
- [**Claude**](https://claude.com/claude-code), by Anthropic: design and code, with Claude Code

## Licence

AERO is free software under the [GNU General Public License v3.0](LICENSE): use it, study it, change it and share it, as long as what you share stays under the same licence.

## Credits

AERO stands on [Chromium](https://www.chromium.org) and the [Chromium Embedded Framework](https://github.com/chromiumembedded/cef). The page in the screenshots is [Airfoil](https://en.wikipedia.org/wiki/Airfoil), from Wikipedia, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Interface icons are from [Lucide](https://lucide.dev) ([licence](assets/icons/LUCIDE_LICENSE.txt)). The block lists come from [EasyList](https://easylist.to), [Liste FR](https://github.com/easylist/listefr) and [uBlock Origin](https://github.com/uBlockOrigin/uAssets) ([licences](assets/filters/README.md)). Weather data by [Open-Meteo.com](https://open-meteo.com/) and place names from [GeoNames](https://www.geonames.org), both under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Every other notice is in [THIRD_PARTY.md](THIRD_PARTY.md). AERO is an independent project, not affiliated with The Browser Company, Google, Microsoft, OpenAI, OpenRouter, Parallel or Exa.
