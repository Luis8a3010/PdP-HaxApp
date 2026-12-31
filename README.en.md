<div align="center">

<img src="cliente/app/icono/logo.png" alt="PdP HaxApp logo" width="180">

# PdP HaxApp

**HaxBall client for Windows: lightweight, with a 3D stadium, 3D football and match analysis.**

[Español](README.md) · **English** · [Português (Brasil)](README.pt-BR.md)

**[Download](../../releases/latest)** · **[Trailer](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[3D football trailer](../../releases/download/v1.3.0/RSx3D-trailer.mp4)** · **[Tutorial](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)** (on-screen text in Spanish)

</div>

![Main menu](docs/imagenes/menu-en.jpg)

> **Unofficial** project, not affiliated with HaxBall or its author. It has no cheats and gives no advantage over other players.

**Contents:** [Features](#features) · [3D football](#3d-football) · [Requirements](#requirements) · [Installation](#installation) · [Controls](#controls) · [Privacy and security](#privacy-and-security) · [Help](#help) · [Development](#development)

## Features

- **Rooms:** join the same rooms as the website and create your own, with `.hbs` maps, password and admin tools.
- **Gameplay:** the same response as HaxBall, with adjustable extrapolation and a connection monitor.
- **Real Soccer:** the ball is only shown out of play once the room confirms it, even with high extrapolation.
- **Three graphics modes:** Classic, with the original look of HaxBall; Light, with flat colours; and Experimental, with depth and a 3D stadium.
- **3D stadium:** ten grounds, players with shirt numbers, five cameras, a crowd with sound and five quality levels.
- **3D football:** 4 on 4 matches with height, against the computer or with friends through a link.
- **Unreal Engine (optional):** 3D football with more realistic players, grass, crowd and lighting.
- **Analysis:** statistics, heatmap, progress and recommendations based on your recordings.
- **Recording:** full matches, goal replays and automatic clips.
- **Two menus:** modern and classic, each with its own match bar to record, chat, adjust the sound and open the menu.
- **Customization:** layered skin workshop, avatar editor, 32 adjustable faces for 3D football, 18 scoreboards, 41 celebrations, key bindings and music control.
- **Languages:** Spanish, English and Brazilian Portuguese.

![A match](docs/imagenes/partida-en.jpg)

![Skin workshop](docs/imagenes/taller-en.jpg)

## 3D football

![3D football](docs/imagenes/futbol3d.jpg)

Real Soccer with height: sprints, jumps, crosses, headers, tackles and throw-ins taken by hand. Includes a referee, cards, goalkeepers, lifelike animations, celebrations, training and three difficulty levels.

Find it in **Play → 3D football**. It is played with mouse and keyboard, keyboard only or a gamepad. To play with friends, everyone needs 1.5.3 or later.

### With Unreal Engine

![3D football with Unreal](docs/imagenes/unreal.jpg)

There are two ways to install it:

- **From the app:** **Settings → More options → Performance → Unreal engine** (in the classic menu, **Settings → Performance**). The graphics card, memory and disk are checked, the app states whether installing it is advisable and which quality to start with, and the download is verified. If it is interrupted, it continues where it stopped.
- **Manually:** download `PdP-HaxApp-…-Unreal.zip` and unzip the whole folder.

The engine is selected in that same section. Only the drawing changes: you play in the same rooms with the same settings. If the engine cannot open, the usual one keeps working.

| Quality | Graphics memory |
|---|---|
| Minimum | 2 GB, DirectX 11 |
| Light | 4 GB |
| Medium | 6 GB |
| High and Ultra | 8 GB |

It needs 8 GB of memory and 1.5 GB of disk. These are estimates from a GeForce RTX 5060, the only card tested so far.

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
| `PdP-HaxApp-…-Unreal.zip` | Portable with the Unreal engine. About 890 MB. |

They are all on the [download page](../../releases/latest). The app tells you about new versions and updates with one button. The Unreal engine can be added later without reinstalling.

### Windows SmartScreen notice

The program isn't digitally signed, so Windows may show "Windows protected your PC". Check that the download comes from this repository and click **More info → Run anyway**. You don't need to turn off your antivirus.

## Controls

### HaxBall

| Key | Action |
|---|---|
| WASD or arrows | Move |
| X, Space, Ctrl or Shift | Kick |
| V / B | Camera / figures (3D stadium) |

### 3D football

| Action | Mouse and keyboard | Keyboard only | Gamepad |
|---|---|---|---|
| Move | WASD | WASD or arrows | Left stick |
| Aim | Cursor | Movement direction | Right stick |
| Shoot; hold for more power | Right click | K or X | B |
| Ground pass | Left click | J or C | A |
| Lofted pass; hold for more distance | E | L | X |
| Through ball | Q | Z | Y |
| Standing tackle, without the ball | Left click | J or C | B |
| Slide tackle, without the ball | Right click | K or X | X |
| Header, with a high ball | Right or left click | K or J | B or A |
| Sprint | Shift | Shift | RT |
| Jump | Space | Space | RB |
| Shield the ball | Ctrl | Ctrl | LT |
| Camera | V | V | View |

### In both

| Key | Action |
|---|---|
| Enter or Tab | Chat |
| F9 / F11 | Record / full screen |
| Esc | Menu |
| Ctrl + K | Search, in the main menu |

They can be changed in **Settings → Keys**. The gamepad must be XInput compatible, such as Xbox controllers.

## Privacy and security

- No ads and no usage statistics. Your recordings and analysis never leave your PC.
- It connects to HaxBall's servers (rooms, sounds and Classic mode textures), the room host, `stun.l.google.com` to link both computers, and GitHub to look for new versions (can be turned off).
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

Written in [Rust](https://rustup.rs). This repository contains the open source code of the HaxBall client, updated to version 1.5.3. **3D football**, the menu, and the graphics engines and stadiums added since 1.4.0 are closed source and are distributed only in the official downloads.

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Architecture and tests](cliente/README.md) (in Spanish)
- [Previous analyzer](docs/analizador.md) (Electron, in Spanish)

Unreal® Engine is a trademark of Epic Games, Inc. in the United States and elsewhere. Third-party licenses are in `LICENSES.txt`, inside each download.
