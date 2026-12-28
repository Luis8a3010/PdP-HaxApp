<div align="center">

<img src="cliente/app/icono/logo.png" alt="Logo de PdP HaxApp" width="220">

# PdP HaxApp

**Juega a HaxBall desde un programa ligero para Windows, y mira qué puedes mejorar en tus partidas.**

**Español** · [English](README.en.md) · [Português (Brasil)](README.pt-BR.md)

### [Descargar la última versión](../../releases/latest)

[![Tráiler de PdP HaxApp](docs/imagenes/video.jpg)](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)

**[Tráiler, 45 segundos](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[Tutorial completo, 3:12](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)**

</div>

![Menú principal](docs/imagenes/menu-es.jpg)

> PdP HaxApp **no es oficial**: no tiene relación con HaxBall ni con su autor. No trae trampas ni ventajas sobre otros jugadores.

## Qué puedes hacer

- **Jugar** en las mismas salas que en la web, con tu nick y tu avatar.
- **Crear salas** y administrarlas, con mapas `.hbs`.
- **Grabar partidas** y volver a verlas.
- **Analizar tus partidas:** estadísticas, mapa de calor, evolución y consejos.
- **Elegir cómo se ve:** tres modos gráficos, 18 marcadores, estadios en 3D al estilo de diez famosos, skins que solo ves tú y las letras a tu gusto.
- **Jugar en 3D:** muñecos con tu camiseta y tu número en vez de fichas, cinco cámaras, hasta en primera persona, y calidad Ligera, Media o Máxima.
- **Ver los goles otra vez:** repetición al marcar y clips que se guardan solos.
- **Controlar tu música** de Spotify, del navegador o de una carpeta tuya, sin salir del juego.
- **Elegir cómo responde:** jugabilidad PdP, con los movimientos suavizados y ayuda en los pases, o Clásica, que responde en el acto. Se cambia en **Ajustes → Conexión**.
- **Estar al día:** avisa cuando hay una versión nueva, cuenta qué trae y se actualiza con un botón, si tú quieres.
- **Usarlo en tu idioma:** español, inglés o portugués de Brasil.

![Una partida](docs/imagenes/partida-es.jpg)

### El estadio en 3D

![El estadio en 3D con muñecos](docs/imagenes/estadio.jpg)

Elige **Ajustes → Gráficos → Experimental** y enciende **Estadio 3D**. Ya en la partida, **B** cambia las fichas por muñecos y **V** pasa de una cámara a otra: Clásica, Televisión, A pie de campo, Detrás de tu jugador y Primera persona. Si tu PC va justo, baja la calidad a Ligera o quédate en Clásico, que es como empieza.

## Instalarlo

Necesitas Windows 10 u 11 de 64 bits. En la [página de descargas](../../releases/latest) hay dos opciones:

| Archivo | Para quién |
|---|---|
| `PdP-HaxApp-…-setup.exe` | **Instalador.** Lo más cómodo: crea el acceso directo y se desinstala desde Windows. No pide permisos de administrador. |
| `PdP-HaxApp-…-portable.zip` | **Portable.** Descomprímelo donde quieras y abre `PdP HaxApp.exe`. |

La primera vez te pide un nick. Después, **Jugar**, eliges una sala y listo.

### Windows dice que protegió mi PC

Es normal. Ese aviso azul sale con los programas que no tienen una firma digital de pago, y este no la tiene. No quiere decir que haya encontrado un virus.

1. Comprueba que lo descargaste de esta página de GitHub. Si quieres estar seguro del todo, mira [cómo comprobarlo](#comprobar-que-es-el-original).
2. Pulsa **Más información**.
3. Pulsa **Ejecutar de todas formas**.

No hace falta desactivar el antivirus. Si alguien te lo pide para instalar esto, no es este programa.

## Teclas

| Tecla | Qué hace |
|---|---|
| WASD o flechas | Moverte |
| X, espacio, Ctrl o Mayús | Patear |
| Enter o Tab | Escribir en el chat |
| Esc | Equipos, ajustes y salir |
| F5, F6, F7 | Canción anterior, pausar o seguir, siguiente |
| F9 | Grabar |
| F11 | Pantalla completa |
| 0 a 7, o la rueda del ratón | Acercar o alejar la cámara |
| V | Cambiar de cámara, con el estadio 3D |
| B | Fichas o muñecos, con el estadio 3D |
| Ctrl + C | Copiar lo marcado en el chat |

Las de moverte, patear, la música y el estadio se cambian en **Ajustes**. El idioma está en **Ajustes → Pantalla**.

## ¿Es seguro?

Todo el código está aquí, a la vista de cualquiera. Esto es lo que hace y lo que no:

- **No pide permisos de administrador** y no arranca solo con Windows.
- **No lleva anuncios** ni manda estadísticas de uso a nadie.
- **Tus replays, grabaciones y análisis no salen de tu PC.**
- **Se conecta a** los servidores de HaxBall, al PC de quien creó la sala y a un servidor público de Google (`stun.l.google.com`), que sirve para que los dos PC se encuentren. Si una sala pide captcha, se abre la página oficial de HaxBall y lo resuelves tú.
- **Pregunta a GitHub si hay una versión nueva** al abrirse, sin mandar nada tuyo. No instala nada hasta que pulses el botón, y antes comprueba que la descarga es la publicada. Se apaga en Ajustes → Partida.
- **Igual que en la web de HaxBall**, la conexión es directa entre jugadores: el PC de quien creó la sala puede ver tu dirección IP.

| Qué guarda | Dónde |
|---|---|
| Ajustes, análisis y registros de fallos | `%APPDATA%\haxball-cliente` |
| Las claves de tus perfiles, cifradas | Administrador de credenciales de Windows |
| Grabaciones y mapas | `Documentos\HaxBall` |

La versión portable usa las mismas carpetas. Al desinstalar no se borra nada de esto, por si vuelves. Si no lo quieres, puedes borrar esas carpetas a mano.

### Comprobar que es el original

Cada versión trae un archivo `SHA256SUMS.txt` con la huella de cada descarga. Abre PowerShell en la carpeta donde lo bajaste y escribe:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

Si sale la misma huella que en `SHA256SUMS.txt`, el archivo es idéntico al publicado. Da igual si las letras salen en mayúsculas.

Las descargas las fabrica GitHub a partir de este código, no el PC de nadie, y GitHub deja firmado de qué versión del código salió cada una. Con su programa [`gh`](https://cli.github.com) se comprueba así, poniendo el nombre de tu archivo y el de este repositorio:

```powershell
gh attestation verify ARCHIVO --repo USUARIO/REPOSITORIO
```

## Preguntas frecuentes

**¿Me pueden vetar por usarlo?** Cada sala decide a quién deja entrar. El programa manda a la sala lo mismo que la web: movimientos, patadas y chat.

**¿Los demás ven mis skins o mi marcador?** No. Solo cambian lo que ves tú.

**No se abre la ventana del captcha.** Instala [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), que es gratuito. Windows 11 ya lo trae.

**Algo falla.** En **Ajustes → Conexión → Ver registros** está lo que pasó. Cuéntalo en [Issues](../../issues), pero no subas los archivos de la carpeta `separadas`: llevan nombres y chat de otras personas.

## Para programadores

Está escrito en [Rust](https://rustup.rs). Para compilarlo y abrirlo:

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Cómo está hecho y cómo probarlo](cliente/README.md)
- [El analizador anterior](docs/analizador.md), hecho con Electron

Las licencias de las bibliotecas que usa van en `LICENSES.txt`, dentro de cada descarga.
