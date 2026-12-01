# Rustle

Open-source, local, **Rust** dictation. A Wispr Flow replacement you own.

**[Download for your computer](https://nbarrett.github.io/rustle/)**: macOS, Windows or Linux. The page picks the file that matches the machine you are on. There is also an iPhone and iPad beta on TestFlight, and a browser version for machines where you cannot install anything.

Hold a hotkey, talk, let go, and the words appear in whatever app you are using. Whisper transcribes your voice **on your own machine**, so the audio never leaves it. That makes it private and free, and nobody can rate-limit it.

![Rustle settings](docs/settings.jpg)

## What it does

### On your computer (macOS, Windows, Linux)

Rustle runs as a **tray / menu-bar app** with a small settings panel.

**hold the hotkey → talk → release → Whisper transcribes on-device → the text goes into the focused app.**

- **Push-to-talk key** of your choice: Globe on a Mac; Right Control, Right Alt, F8 or F9 elsewhere.
- **No clipped first words.** The microphone stays open with a one-second pre-roll, so whatever you say just before the key goes down is still captured. After five minutes without dictation the microphone closes, so the orange indicator on a Mac goes out, and it reopens the next time you press the hotkey. That first dictation after a quiet spell has no pre-roll.
- **Live HUD.** A small grey panel shows the words as you speak.
- **Word corrections.** Teach Rustle the names and terms Whisper gets wrong. Corrections are applied to every transcript and also fed to Whisper as vocabulary hints.
- **British spellings and tidy punctuation.** Output uses UK English spelling, and Whisper's stray punctuation, silence ellipses and filler outros are cleaned up.
- **Whisper models** from base.en to large-v3, downloaded from the settings panel.
- **Microphone picker**, **launch at login**, and a status indicator (Listening / Transcribing / Typed).
- **Export and import** corrections and dictation history as a JSON file, to copy the same list to another computer.
- **Updates itself.** Installed copies check GitHub for a newer release and offer **Install update** in settings. Each release lists every commit since the previous one.

On a Mac, words are typed into the app as you speak. On Windows and Linux the HUD still updates live, and the finished transcript is pasted on release (Ctrl+V). Linux paste needs `xdotool` (X11), `wtype` or `ydotool`. Wayland global hotkeys are limited; X11 is the path that works today.

### On iPhone and iPad (TestFlight beta)

A standalone hold-to-talk app for iOS and iPadOS 16 or later, using the same on-device Whisper. Download a model in General, hold the microphone button, speak, release, then copy the transcript into Messages, Mail or wherever you need it. You do not need to turn off Apple Dictation or install a keyboard. See [iPhone and iPad beta](#iphone-and-ipad-beta) below.

### In the browser (locked-down machines)

If you cannot install software or grant permissions, use [Rustle in the browser](web/README.md) at **https://nbarrett.github.io/rustle/**. Press **Start the browser version** and it runs in that tab, with nothing to install.

The desktop app needs macOS Accessibility and Input Monitoring. Those live in a system-wide database protected by System Integrity Protection, only an administrator can unlock them, and there is no per-user equivalent. On a managed work machine you will not be given them.

The browser version needs none of that: no Homebrew, no Node, no Rust, no command line tools, no admin password, nothing in Privacy and Security. Speech is still transcribed on the machine, audio never leaves the tab, and transcript history stays in that browser's local storage.

What you give up is the global hotkey and typing into the focused app. You switch to the tab, hold a key, speak, and press Cmd+V where you want the text. Corrections, punctuation tidy-up and British spellings come from the same Rust code as the desktop app, compiled to WebAssembly, so the two cannot behave differently.

To host it yourself, build it on a machine you control:

```bash
pnpm install && pnpm run web:build
```

That writes a static site to `dist-web/`, which you can host anywhere over HTTPS. Toolchain setup without admin rights or Homebrew is in [web/README.md](web/README.md).

## Install

### Prebuilt apps

Use the [download page](https://nbarrett.github.io/rustle/), or pick a file from the [latest release](https://github.com/nbarrett/rustle/releases/latest):

| Computer | File |
|---|---|
| macOS (Apple Silicon) | `Rustle-macos-aarch64.dmg` |
| Windows (x64) | `Rustle-windows-x64-setup.exe` |
| Linux (x64) | `Rustle-linux-x64.AppImage` or `.deb` |

The first install is by hand; after that the app updates itself.

A Mac DMG does not have to go in `/Applications`. Open it, put `Rustle.app` in your home folder or Downloads, and open it from there. The lock-down that blocks `/Applications` does not usually block a user folder.

### Permissions (one time)

**macOS**: if you opened Rustle from the DMG, first launch copies it into Applications. A setup panel then asks for Microphone, Input Monitoring and Accessibility. Allow the microphone prompt and turn the other two switches on. Rustle restarts itself once Input Monitoring and Accessibility are granted.

The GitHub download is not Apple-notarised yet. If macOS shows **Open Anyway**, use it once for that copy.

In System Settings → Privacy & Security:

- **Microphone**: to record what you say
- **Input Monitoring**: to hear the global hotkey
- **Accessibility**: to type into the focused app

Grant these to whatever launches Rustle: your terminal while developing, or the built `.app` once installed. Quit and reopen it after granting, because the grant only takes effect on a fresh start.

If you keep the default **fn (Globe)** hotkey, also set **System Settings → Keyboard → "Press 🌐 key to: Do Nothing"**, otherwise macOS grabs fn for its own dictation or emoji picker.

**Windows**: allow the microphone when asked. The low-level keyboard hook needs no special settings.

**Linux**: allow the microphone. Global keys and paste work most reliably on X11. On Wayland you may need to be in the `input` group, and you still need `xdotool`, `wtype` or `ydotool` to paste.

## Build from source

### Prerequisites

- **Rust** via [rustup](https://rustup.rs)
- **cmake** (whisper-rs compiles whisper.cpp)
- **Node.js** and **pnpm** (the repo has a pnpm lockfile, and CI uses pnpm)
- **macOS:** Xcode command line tools (`xcode-select --install`)
- **Windows:** Visual Studio C++ build tools
- **Linux:** a C compiler, ALSA/PipeWire headers, and WebKitGTK for the Tauri UI (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libasound2-dev`, `libx11-dev`, `libxtst-dev`)
- **Browser version:** `wasm-pack` as well (see [web/README.md](web/README.md))

### Run the desktop app

```bash
pnpm install
pnpm start
```

A tray icon appears. Click it (or **Open Rustle Settings**) to open the panel. Download a model if you have not already (base.en is the quick start), pick your hotkey and microphone, and hold the hotkey in any text field.

On macOS, grant Microphone, Input Monitoring and Accessibility to the process that launched it (often Terminal, or the `rustle-app` binary under `target/`).

If you cannot install pnpm, `npm install && npx tauri dev` also runs the desktop app. The browser build scripts call pnpm, so they need it.

### The terminal build (no UI)

Handy for a quick test without the app wrapper:

```bash
cargo run -p rustle-core --bin rustle-cli
```

It reads the same saved settings and prints what it hears.

### Replaying a recording

Rustle keeps the audio of the last 20 dictations as WAV files in the `clips/` folder next to its config. To rerun Whisper on one, with your corrections as vocabulary:

```bash
cargo run -p rustle-core --example replay_clip -- <path-to-clip.wav>
```

### Where things live

Config, downloaded models and saved clips are under the OS app-data folder: `~/Library/Application Support/rustle/` on a Mac, `%APPDATA%\rustle` on Windows, `~/.config/rustle` on Linux. The bundled `download-model.sh` still works too, and drops models into a local `models/` folder that the terminal build will also find.

## Project layout

- `core/`: the dictation engine. Config, audio capture with pre-roll, Whisper transcription, transcript clean-up and UK spellings, hotkey listening, text insertion per platform, model downloads and the clip archive. Also builds `rustle-cli`.
- `src-tauri/`: the Tauri tray app (tray icon, settings window, HUD, updater) and the iOS project under `src-tauri/gen/apple/`.
- `ui/`: the settings panel and HUD (TypeScript, built with Vite).
- `web/`: the browser version. `web/wasm/` compiles the core clean-up and corrections to WebAssembly; `web/app/` is the page and its transcription worker.
- `docs/`: the GitHub Pages site (download page, iOS privacy policy) plus [dictation behaviour](docs/dictation-behaviour.md) and [iPad beta](docs/ios-testflight.md) notes.
- `tools/`: release notes, the iOS TestFlight build, and a local build-and-restart script.

## Roadmap

1. **Spike** *(done)*: record → transcribe → print.
2. **Type anywhere** *(done)*: global hotkey plus text insertion into the focused app.
3. **Menu-bar app** *(done)*: a Tauri tray app with settings, a model picker, corrections, launch at login and self-updates.
4. **Browser version** *(done)*: the same clean-up code in WebAssembly, for machines where you cannot install anything.
5. **iPhone and iPad** *(TestFlight beta)*: standalone hold-to-talk with copy-out.
6. **Cleanup pass** *(planned)*: run the raw transcript through a local LLM (Ollama) to strip filler and fix punctuation.
7. **Keyboards** *(experimental)*: a Rustle keyboard for iOS so WhatsApp, Mail and Notes can take the words directly, then the Android equivalent. The iOS keyboard sources are in the repo but excluded from the beta.
8. **Store releases**: App Store and Google Play, and a notarised Mac download.

### iPhone and iPad beta

The iOS build uses the bundle id `io.github.nbarrett.rustle` and supports iPhone and iPad on iOS/iPadOS 16 or later. Speech is processed on the device.

The experimental keyboard sources remain in the repository but are excluded from the beta. They are not an approved or tested distribution feature.

Build the signed TestFlight package with Xcode, XcodeGen, the Apple developer account and the installed iOS Rust target:

```bash
pnpm build:ios-testflight 1
```

Use a new positive build number for each upload. The script checks desktop compilation and tests before archiving and exporting. It keeps the previous archive, does not upload, and does not commit or push. See [iPad beta preparation and acceptance](docs/ios-testflight.md).

Android is a separate source build using `npx tauri android init` and `npx tauri android dev`.

## Why this exists

Whisper (the speech model) is open and runs beautifully offline on Apple Silicon. What you pay a subscription for is really a tidy hotkey, a cleanup pass and a nice wrapper. That is a lovely bit of Rust to write yourself, and it means nobody can ever cap your own dictation again.

Prior art worth reading: [Handy](https://github.com/cjpais/Handy) already does much of this in Rust + Tauri.

## Licence

MIT. See [LICENSE](LICENSE).
