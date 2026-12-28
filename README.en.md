<div align="center">

<img src="cliente/app/icono/logo.png" alt="PdP HaxApp logo" width="220">

# PdP HaxApp

**Play HaxBall from a lightweight Windows program, and see what you can improve in your matches.**

[Español](README.md) · **English** · [Português (Brasil)](README.pt-BR.md)

### [Download the latest version](../../releases/latest)

[![PdP HaxApp trailer](docs/imagenes/video.jpg)](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)

**[Trailer, 45 seconds](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[Full tour, 3:12](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)** (on-screen text in Spanish)

</div>

![Main menu](docs/imagenes/menu-en.jpg)

> PdP HaxApp is **unofficial**: it is not affiliated with HaxBall or its author. It has no cheats and gives no advantage over other players.

## What you can do

- **Play** in the same rooms as on the website, with your nick and avatar.
- **Create rooms** and manage them, with `.hbs` maps.
- **Record matches** and watch them again.
- **Analyze your matches:** stats, heatmap, progress and tips.
- **Choose how it looks:** three graphics modes, 18 scoreboards, 3D stadiums styled after ten famous grounds, skins only you can see, and the lettering you like.
- **Play in 3D:** figures with your shirt and number instead of discs, five cameras, even first person, and Light, Medium or Maximum quality.
- **Watch goals again:** a replay when someone scores, and clips that save themselves.
- **Control your music** from Spotify, your browser or a folder of your own, without leaving the game.
- **Choose how it responds:** PdP gameplay, with smoothed movement and a little help with passes, or Classic, which responds instantly. Switch in **Settings → Connection**.
- **Stay up to date:** it tells you when there's a new version and what's in it, and updates with one button, if you want.
- **Use it in your language:** Spanish, English or Brazilian Portuguese.

![A match](docs/imagenes/partida-en.jpg)

### The 3D stadium

![The 3D stadium with figures](docs/imagenes/estadio.jpg)

Go to **Settings → Graphics → Experimental** and turn on **3D stadium**. Once in a match, **B** swaps the discs for figures and **V** goes from one camera to the next: Classic, Television, Pitch side, Behind your player and First person. If your PC struggles, lower the quality to Light or stay in Classic, which is how it starts.

## Install it

You need 64-bit Windows 10 or 11. The [download page](../../releases/latest) has two options:

| File | Who it's for |
|---|---|
| `PdP-HaxApp-…-setup.exe` | **Installer.** The easiest way: it creates the shortcut and can be uninstalled from Windows. It doesn't ask for administrator rights. |
| `PdP-HaxApp-…-portable.zip` | **Portable.** Unzip it wherever you like and open `PdP HaxApp.exe`. |

The first time, it asks for a nick. Then press **Play**, pick a room and you're in.

### Windows says it protected my PC

That's expected. That blue notice shows up for programs without a paid digital signature, and this one doesn't have it. It doesn't mean a virus was found.

1. Check that you downloaded it from this GitHub page. To be completely sure, see [how to check it](#check-that-its-the-original).
2. Click **More info**.
3. Click **Run anyway**.

You don't need to turn off your antivirus. If someone asks you to do that to install this, it isn't this program.

## Keys

| Key | What it does |
|---|---|
| WASD or arrows | Move |
| X, space, Ctrl or Shift | Kick |
| Enter or Tab | Type in the chat |
| Esc | Teams, settings and leave |
| F5, F6, F7 | Previous song, pause or resume, next |
| F9 | Record |
| F11 | Full screen |
| 0 to 7, or the mouse wheel | Zoom the camera in or out |
| V | Change camera, with the 3D stadium |
| B | Discs or figures, with the 3D stadium |
| Ctrl + C | Copy what you selected in the chat |

You can change the move, kick, music and stadium keys in **Settings**. The language is in **Settings → Display**.

## Is it safe?

All the code is here for anyone to read. This is what it does and doesn't do:

- **It doesn't ask for administrator rights** and doesn't start with Windows.
- **It has no ads** and sends no usage statistics to anyone.
- **Your replays, recordings and analysis never leave your PC.**
- **It connects to** HaxBall's servers, the PC of whoever created the room, and a public Google server (`stun.l.google.com`) that helps the two PCs find each other. If a room asks for a captcha, HaxBall's official page opens and you solve it yourself.
- **It asks GitHub if there's a new version** when it opens, without sending anything of yours. It installs nothing until you press the button, and first checks that the download is the published one. Turn it off in Settings → Match.
- **Just like on the HaxBall website**, players connect directly: the PC of whoever created the room can see your IP address.

| What it stores | Where |
|---|---|
| Settings, analysis and error logs | `%APPDATA%\haxball-cliente` |
| Your profile keys, encrypted | Windows Credential Manager |
| Recordings and maps | `Documents\HaxBall` |

The portable version uses the same folders. Uninstalling doesn't delete any of this, in case you come back. If you don't want it, you can delete those folders yourself.

### Check that it's the original

Every version comes with a `SHA256SUMS.txt` file with the fingerprint of each download. Open PowerShell in your download folder and type:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

If you get the same fingerprint as in `SHA256SUMS.txt`, the file is identical to the published one. Upper or lower case doesn't matter.

GitHub builds the downloads from this code, not anyone's PC, and signs a record of which version of the code each one came from. You can check it with its [`gh`](https://cli.github.com) program, using the name of your file and of this repository:

```powershell
gh attestation verify FILE --repo USER/REPOSITORY
```

## Common questions

**Can I get banned for using it?** Each room decides who can join. The program sends the room the same things the website does: movement, kicks and chat.

**Can other players see my skins or scoreboard?** No. They only change what you see.

**The captcha window doesn't open.** Install [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), which is free. Windows 11 already includes it.

**Something is wrong.** **Settings → Connection → View logs** shows what happened. Tell us in [Issues](../../issues), but don't upload the files in the `separadas` folder: they contain other people's names and chat.

## For developers

It's written in [Rust](https://rustup.rs). To build and open it:

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [How it works and how to test it](cliente/README.md) (in Spanish)
- [The previous analyzer](docs/analizador.md), made with Electron (in Spanish)

The licenses of the libraries it uses are in `LICENSES.txt`, inside each download.
