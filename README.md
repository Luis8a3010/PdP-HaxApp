<div align="center">

<img src="cliente/app/icono/logo.png" alt="Logo de PdP HaxApp" width="180">

# PdP HaxApp

**Cliente de HaxBall para Windows: ligero, con estadio en 3D, Fútbol 3D y análisis de partidas.**

**Español** · [English](README.en.md) · [Português (Brasil)](README.pt-BR.md)

**[Descargar](../../releases/latest)** · **[Tráiler](../../releases/download/v1.1.0/PdP-HaxApp-trailer.mp4)** · **[Tráiler del Fútbol 3D](../../releases/download/v1.3.0/RSx3D-trailer.mp4)** · **[Tutorial](../../releases/download/v1.1.0/PdP-HaxApp-tutorial.mp4)**

</div>

![Menú principal](docs/imagenes/menu-es.jpg)

> Proyecto **no oficial**, sin relación con HaxBall ni con su autor. No incluye trampas ni ventajas sobre otros jugadores.

**Contenido:** [Características](#características) · [Fútbol 3D](#fútbol-3d) · [Requisitos](#requisitos) · [Instalación](#instalación) · [Controles](#controles) · [Privacidad y seguridad](#privacidad-y-seguridad) · [Ayuda](#ayuda) · [Desarrollo](#desarrollo)

## Características

- **Salas:** acceso a las mismas salas que la web y creación de salas propias, con mapas `.hbs`, contraseña y herramientas de administración.
- **Jugabilidad:** la misma respuesta que en HaxBall, con extrapolación configurable y monitor de conexión.
- **Real Soccer:** el balón solo se muestra fuera cuando la sala confirma la salida, también con extrapolación alta.
- **Tres modos gráficos:** Clásico, con el aspecto original de HaxBall; Ligero, de colores lisos, y Experimental, con volumen y estadio en 3D.
- **Estadio en 3D:** diez estadios, jugadores con dorsal, cinco cámaras, público con sonido y cinco niveles de calidad.
- **Fútbol 3D:** partidos de 4 contra 4 con altura, contra el programa o con amigos mediante un enlace.
- **Unreal Engine (opcional):** el Fútbol 3D con jugadores, césped, público e iluminación más realistas.
- **Análisis:** estadísticas, mapa de calor, evolución y recomendaciones a partir de las grabaciones.
- **Grabación:** partidas completas, repetición de goles y clips automáticos.
- **Dos menús:** moderno y clásico, cada uno con su propia barra de partida para grabar, chatear, ajustar el sonido y abrir el menú.
- **Personalización:** taller de skins por capas, editor de avatar, 32 caras retocables para el Fútbol 3D, 18 marcadores, 41 celebraciones, teclas y control de la música.
- **Idiomas:** español, inglés y portugués de Brasil.

![Una partida](docs/imagenes/partida-es.jpg)

![Taller de skins](docs/imagenes/taller-es.jpg)

## Fútbol 3D

![Fútbol 3D](docs/imagenes/futbol3d.jpg)

Real Soccer con altura: carrera, salto, centros, remates de cabeza, entradas y saques de banda con la mano. Incluye árbitro, tarjetas, portero, animaciones de persona, celebraciones, entrenamiento y tres niveles de dificultad.

Está en **Jugar → Fútbol 3D**. Se juega con ratón y teclado, solo con teclado o con mando. Para jugar con amigos, todos necesitan la 1.5.3 o posterior.

### Con Unreal Engine

![Fútbol 3D con Unreal](docs/imagenes/unreal.jpg)

Hay dos formas de instalarlo:

- **Desde la aplicación:** **Ajustes → Más opciones → Rendimiento → Motor Unreal** (en el menú clásico, **Ajustes → Rendimiento**). Se analizan la tarjeta gráfica, la memoria y el disco, se indica si conviene instalarlo y en qué calidad empezar, y se descarga con comprobación de integridad. Si la descarga se corta, continúa donde quedó.
- **A mano:** descarga `PdP-HaxApp-…-Unreal.zip` y descomprímelo entero.

El motor se cambia en ese mismo apartado. Solo cambia cómo se dibuja: se juega en las mismas salas y con los mismos ajustes. Si el motor no puede abrirse, sigue el de siempre.

| Calidad | Memoria de la gráfica |
|---|---|
| Mínima | 2 GB, DirectX 11 |
| Ligera | 4 GB |
| Media | 6 GB |
| Alta y Ultra | 8 GB |

Pide 8 GB de memoria y 1,5 GB de disco. Son estimaciones a partir de una GeForce RTX 5060, la única gráfica probada hasta ahora.

## Requisitos

| | HaxBall | Fútbol 3D, mínimo | Fútbol 3D, recomendado |
|---|---|---|---|
| **Sistema** | Windows 10 u 11, 64 bits | Windows 10 u 11, 64 bits | Windows 10 u 11, 64 bits |
| **Procesador** | 2 núcleos | 4 hilos, 2,5 GHz | 4 núcleos, 3 GHz |
| **Memoria** | 4 GB | 4 GB | 8 GB |
| **Gráfica** | DirectX 11 u OpenGL 2.1 | DirectX 11 u OpenGL 3.3: GeForce GT 1030, Radeon Vega 8 o Intel Iris Xe | GeForce GTX 1650, Radeon RX 570 o superior |
| **Disco** | 100 MB | 100 MB | 100 MB |
| **Calidad esperada** | — | Ligera, 720p, 60 FPS | Media, 1080p, 60 FPS |

Los requisitos del Fútbol 3D son estimaciones a partir de mediciones propias. **Ajustes → Imagen → Medir ahora** elige la mejor configuración para tu PC. En gráficas con OpenGL 3.1 o 3.2 también se abre, con la calidad reducida y sin garantía de fluidez.

## Instalación

| Archivo | Uso |
|---|---|
| `PdP-HaxApp-…-setup.exe` | Instalador. No pide permisos de administrador. |
| `PdP-HaxApp-…-portable.zip` | Portable: descomprime y abre `PdP HaxApp.exe`. |
| `PdP-HaxApp-…-Unreal.zip` | Portable con el motor Unreal. Unos 890 MB. |

Todos están en la [página de descargas](../../releases/latest). La aplicación avisa de las versiones nuevas y se actualiza con un botón. El motor Unreal se puede añadir después, sin repetir la instalación.

### Aviso de Windows SmartScreen

El programa no tiene firma digital, así que Windows puede mostrar «Windows protegió su PC». Comprueba que la descarga viene de este repositorio y pulsa **Más información → Ejecutar de todas formas**. No hace falta desactivar el antivirus.

## Controles

### HaxBall

| Tecla | Acción |
|---|---|
| WASD o flechas | Moverse |
| X, Espacio, Ctrl o Mayús | Patear |
| V / B | Cámara / muñecos (estadio 3D) |

### Fútbol 3D

| Acción | Ratón y teclado | Solo teclado | Mando |
|---|---|---|---|
| Moverse | WASD | WASD o flechas | Palanca izquierda |
| Apuntar | Cursor | Dirección de movimiento | Palanca derecha |
| Tirar; mantenido, con más fuerza | Clic derecho | K o X | B |
| Pase raso | Clic izquierdo | J o C | A |
| Pase por alto; mantenido, más lejos | E | L | X |
| Pase al hueco | Q | Z | Y |
| Entrada de pie, sin la pelota | Clic izquierdo | J o C | B |
| Barrida, sin la pelota | Clic derecho | K o X | X |
| Remate de cabeza, con un balón alto | Clic derecho o izquierdo | K o J | B o A |
| Correr | Mayús | Mayús | RT |
| Saltar | Espacio | Espacio | RB |
| Proteger la pelota | Ctrl | Ctrl | LT |
| Cámara | V | V | View |

### En ambos

| Tecla | Acción |
|---|---|
| Enter o Tab | Chat |
| F9 / F11 | Grabar / pantalla completa |
| Esc | Menú |
| Ctrl + K | Buscar, en el menú principal |

Se cambian en **Ajustes → Teclas**. El mando debe ser compatible con XInput, como los de Xbox.

## Privacidad y seguridad

- Sin anuncios ni estadísticas de uso. Tus grabaciones y análisis no salen de tu PC.
- Se conecta a los servidores de HaxBall (salas, sonidos y texturas del modo Clásico), al anfitrión de la sala, a `stun.l.google.com` para enlazar los dos equipos y a GitHub para buscar versiones nuevas (se puede desactivar).
- Como en la web de HaxBall, el anfitrión de la sala puede ver tu dirección IP.
- Los ajustes se guardan en `%APPDATA%\haxball-cliente`, las grabaciones en `Documentos\HaxBall` y las claves en el Administrador de credenciales de Windows. Al desinstalar no se borran.

### Verificar una descarga

Compara la huella del archivo con la de `SHA256SUMS.txt`, en la página de descargas:

```powershell
Get-FileHash .\PdP-HaxApp-*
```

## Ayuda

- **La ventana del captcha no se abre:** instala [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/).
- **Error de OpenGL al abrir:** instala el controlador del fabricante de tu tarjeta gráfica.
- **Otro problema:** abre un [Issue](../../issues) con lo que salga en **Ajustes → Conexión → Ver registros**. No subas los archivos de la carpeta `separadas`: contienen nombres y chat de otras personas.

## Desarrollo

Escrito en [Rust](https://rustup.rs). Este repositorio contiene el código abierto del cliente de HaxBall, actualizado a la versión 1.5.3. El **Fútbol 3D**, el menú y los motores gráficos y estadios incorporados desde la 1.4.0 son de código cerrado y se distribuyen únicamente en las descargas oficiales.

```powershell
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
```

- [Arquitectura y pruebas](cliente/README.md)
- [Analizador anterior](docs/analizador.md) (Electron)

Unreal® Engine es una marca de Epic Games, Inc. en Estados Unidos y otros países. Las licencias de terceros van en `LICENSES.txt`, dentro de cada descarga.
