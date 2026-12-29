<div align="center">

<img src="cliente/app/icono/logo.png" alt="PdP HaxApp logo" width="180">

# PdP HaxApp

**HaxBall client for Windows: lightweight, with a 3D stadium, 3D football and match analysis.**

[Español](README.md) · **English** · [Português (Brasil)](README.pt-BR.md)

**[Download](../../releases/latest)** · **[Trailer](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[3D football trailer](../../releases/download/v1.3.0/RSx3D-trailer.mp4)** · **[Tutorial](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)** (on-screen text in Spanish)

</div>

![Main menu](docs/imagenes/menu-en.jpg)

> **Unofficial** project, not affiliated with HaxBall or its author. It has no cheats and gives no advantage over other players.

## Features

- **Rooms:** join the same rooms as the website or create your own, with `.hbs` maps, password and admin tools.
- **3D football:** 4 on 4 matches with height, against the computer or with friends through a link.
- **3D stadium:** ten grounds, figures with shirt numbers, five cameras, a crowd with sound and four quality levels.
- **Analysis:** stats, heatmap, progress and tips from your recordings.
- **Recording:** full matches, goal replays and automatic clips.
- **Gameplay:** PdP, with smoothed movement, or Classic, with instant response.
- **Customization:** three graphics modes, 18 scoreboards, skins, 41 celebrations, keys and music control.
- **Languages:** Spanish, English and Brazilian Portuguese.

![A match](docs/imagenes/partida-en.jpg)

## 3D football

![3D football](docs/imagenes/futbol3d.jpg)

Real Soccer with height: sprints, jumps, crosses, headers, tackles and throw-ins taken by hand. Includes a referee, cards, goalkeepers, lifelike animations, celebrations, training and three difficulty levels.

Find it in **Play → 3D football**. To play with friends, everyone needs the same version of the app.

## Requirements

| | HaxBall | 3D football, minimum | 3D football, recommended |
|---|---|---|---|
| **System** | Windows 10 or 11, 64-bit | Windows 10 or 11, 64-bit | Windows 10 or 11, 64-bit |
| **Processor** | 2 cores | 4 threads, 2.5 GHz | 4 cores, 3 GHz |
| **Memory** | 4 GB | 4 GB | 8 GB |
| **Graphics** | DirectX 11 or OpenGL 2.1 | DirectX 11 or OpenGL 3.3: GeForce GT 1030, Radeon Vega 8 or Intel Iris Xe | GeForce GTX 1650, Radeon RX 570 or better |
| **Disk** | 100 MB | 100 MB | 100 MB |
| **Expected quality** | — | Light, 720p, 60 FPS | Medium, 1080p, 60 FPS |

The 3D football requirements are estimates based on our own measurements. **Settings → Picture → Measure now** picks the best settings for your PC. It also opens on OpenGL 3.1 or 3.2 graphics, at reduced quality and with no guarantee of smoothness.

## Installation

| File | Use |
|---|---|
| `PdP-HaxApp-…-setup.exe` | Installer. It doesn't ask for administrator rights. |
| `PdP-HaxApp-…-portable.zip` | Portable: unzip it and open `PdP HaxApp.exe`. |

Both are on the [download page](../../releases/latest). The app tells you about new versions and updates with one button.

### Windows SmartScreen notice

The program isn't digitally signed, so Windows may show "Windows protected your PC". Check that the download comes from this repository and click **More info → Run anyway**. You don't need to turn off your antivirus.

## Controls

| Key | HaxBall | 3D football |
|---|---|---|
| WASD or arrows | Move | Move |
| X | Kick | Shoot |
| C | — | Pass; hold for a lofted pass |
| Z | — | Through ball; without the ball, tackle |
| Space | Kick | Jump |
| Shift | Kick | Sprint |
| Enter or Tab | Chat | Chat |
| V / B | Camera / figures (3D stadium) | Camera |
| F9 / F11 | Record / full screen | Record / full screen |
| Esc | Menu | Menu |
| Ctrl + K | Search, in the main menu | Search, in the main menu |

Change them in **Settings → Keys**.

## Privacy and security

- No ads and no usage statistics. Your recordings and analysis never leave your PC.
- It connects to HaxBall's servers, the room host, `stun.l.google.com` to link both computers, and GitHub to look for new versions (can be turned off).
- As on the HaxBall website, the room host can see your IP address.
- Settings are stored in `%APPDATA%\haxball-cliente`, recordings in `Documents\HaxBall` and keys in the Windows Credential Manager. Uninstalling doesn't delete them.

### Verify a download

Compare the file's hash with the one in `SHA256SUMS.txt`, on the download page:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

## Help

- **The captcha window doesn't open:** install [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/).
- **OpenGL error on start:** install the driver from your graphics card's manufacturer.
- **Something else:** open an [Issue](../../issues) with what **Settings → Connection → View logs** shows. Don't upload the files in the `separadas` folder: they contain other people's names and chat.

## Development

Written in [Rust](https://rustup.rs). This repository contains the application's open source code, at version 1.3.0. **3D football** and what is new in 1.4.0 (menu, graphics engine and stadiums) are closed source and only come in the official downloads.

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Architecture and tests](cliente/README.md) (in Spanish)
- [Previous analyzer](docs/analizador.md) (Electron, in Spanish)

Third-party licenses are in `LICENSES.txt`, inside each download.
