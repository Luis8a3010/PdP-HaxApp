# PdP HaxApp por dentro

Cómo está hecho y cómo probarlo. Para descargarlo y usarlo, mira el [README principal](../README.md). El plan completo está en el [diseño](../docs/superpowers/specs/2026-12-27-cliente-rust-design.md).

- `idiomas`: los textos en español, inglés y portugués de Brasil.
- `nucleo`: física, mapas `.hbs`, reglas y estado de la sala.
- `replays`: lectura y escritura de `.hbr2`, y el programa `reproducir`.
- `analisis`: estadísticas, consejos y evolución a partir de los replays, y el programa `analizar`.
- `red`: lista de salas, conexión, salas propias, sincronización y grabación de la partida. No sabe nada de la ventana.
- `app`: ventana, dibujo, teclas, sonido, captcha y pantallas de análisis.
- `empaquetar`: el instalador y el ZIP portable.
- `arbitro`: programas de Node que calculan lo mismo con node-haxball para comparar. No forman parte del cliente.
- `pruebas`: partidas y mapas inventados, sus huellas y sus cifras.

## Probarlo

Hace falta [Rust](https://rustup.rs). Desde la raíz del repositorio:

```sh
cargo run --release --manifest-path cliente/Cargo.toml --bin pdp-haxapp
cargo run --release --manifest-path cliente/Cargo.toml --bin reproducir -- partida.hbr2
cargo test --manifest-path cliente/Cargo.toml
```

El programa queda en `cliente/target/release/pdp-haxapp.exe`. Solo funciona en Windows.

| Tecla | Acción |
|---|---|
| WASD o flechas | Moverse |
| X, espacio, Ctrl, Mayús o 0 numérico | Patear |
| Enter o Tab | Escribir en el chat. Tab completa un nombre tras `@`, y las flechas recuperan mensajes |
| Esc | Ver la sala: equipos, ajustes y salir |
| P | Pausar o seguir, si eres administrador |
| F5, F6 y F7 | Canción anterior, pausar o seguir, y siguiente |
| F9 | Empezar o terminar una grabación |
| F11 | Pantalla completa |
| 0 a 7, o la rueda del ratón | Acercar o alejar la cámara |
| V | Cambiar de cámara, con el estadio 3D |
| B | Cambiar entre fichas y muñecos, con el estadio 3D |
| Ctrl + C | Copiar lo marcado en el chat |

Las teclas de moverse, patear y el estadio se cambian en Ajustes. Si asignas la P a otra cosa, deja de pausar. En el chat funcionan `/avatar`, `/clear_avatar`, `/extrapolation` y `/store`, que guarda el mapa de la sala. Los de administrar están más abajo. Cualquier otra cosa que empiece por `/` se queda en el PC.

- **Gráficos:** en Ajustes se elige entre Clásico, parecido a HaxBall, Ligero, de colores lisos, y Experimental, con volumen. Cada modo guarda sus propios colores, franjas, nombres, aro y flechas. El experimental trae además tres estilos (De día, Noche con focos y Cámara 3D) y siete controles: textura, luz, sombras, relieve, estela, redes e inclinación. Solo cambia lo que se ve: cada disco está en el mismo sitio en los tres modos.
- **Ping:** abajo a la izquierda se ven el habitual, el peor del último minuto y una barra por segundo; en rojo, las medidas que no volvieron.
- **Monitor de conexión:** se abre pulsando sobre el ping, abajo a la izquierda, o en Ajustes → Conexión. Enseña el último minuto: el ping, los paquetes que no volvieron y los ratos de más de 0,4 segundos en que la partida no avanzó. Usa la medida que ya se manda cada segundo, así que no carga la conexión. En una sala propia no hay nada que medir.
- **Registros:** en Ajustes → Conexión, «Ver registros» abre `%APPDATA%\haxball-cliente`.
- **Si la partida deja de coincidir:** el programa compara la suya con la del anfitrión. Hay salas que alargan la celebración de algunos goles sin decirlo: eso lo corrige solo en la siguiente comprobación, sin salir. Si se separan por otra causa, avisa y ofrece volver a entrar, y apunta lo que pasó justo antes en `%APPDATA%\haxball-cliente\diagnostico.txt`. Ahí van también los fallos del propio programa. En la carpeta `separadas`, al lado, guarda la partida desde la última vez que coincidía hasta que vuelve a coincidir, sales de la sala o pasa alrededor de un minuto: `reproducir` la repite y dice en qué fotogramas falla. Lleva nombres y chat. Nada de esto sale de tu PC.
- **Idioma:** en Ajustes → Pantalla, y la primera vez junto al nick. Empieza con el de Windows; si no es ninguno de los tres, en inglés. El chat y los nombres de las salas se ven como los escribió cada uno.
- **Menú:** en Ajustes → Pantalla se elige entre Moderno, con los apartados como texto sobre una cancha difuminada, y Clásico, con la tabla de HaxBall. El moderno se maneja con las flechas, Enter y Esc, o con el ratón. Sus letras, Archivo y Schibsted Grotesk, van dentro del programa con [licencia libre](app/letras).
- **Emoticonos:** se ven en color en las salas, nicks, avatares, chat y anuncios, con los dibujos del propio Windows. Para escribirlos, Win + punto con el chat abierto. Las banderas, que Windows no trae, son de [flag-icons](https://github.com/lipis/flag-icons) y van dentro del programa con [licencia libre](app/banderas).
- **Salas guardadas:** en Jugar → Guardadas se apunta el nombre y el enlace de una sala que no sale en la lista. Dentro de ella basta con pulsar «Guardar sala».
- **Sonidos:** en Ajustes → Sonido se elige entre los modernos, hechos por el propio programa, y los originales de HaxBall. Estos no van incluidos: se descargan de haxball.com la primera vez.
- **Jugabilidad:** en Ajustes → Conexión. **PdP** desliza a su sitio a los demás y a la pelota y ayuda un poco con los pases; lo cuenta el punto «Saltos y pases». **Clásica** no suaviza nada: cada imagen es la partida calculada con toda la extrapolación, así que tu ficha responde en el acto y los demás pueden dar saltos si la conexión va mal. La patada dura exactamente lo que pulsas, la extrapolación automática no actúa y el borde de las fichas va centrado en su tamaño real.
- **Versiones nuevas:** al abrirse, y luego cada seis horas, pregunta a GitHub por la última. Si hay otra, sale un aviso en el menú, nunca durante una partida, con lo que trae. «Actualizar y reiniciar» descarga el ZIP, comprueba su SHA-256 con el que da GitHub, cambia el programa y lo vuelve a abrir. Si algo falla, se queda el que estaba. Se apaga en Ajustes → Partida, donde también se puede buscar a mano.
- **Extrapolación:** hasta 1000 ms, en Ajustes → Conexión o con `/extrapolation 1000`. La automática, apagada de serie, la sube hasta 200 ms solo cuando casi todas tus teclas llegan tarde, y la baja después. Escribir una cifra en el chat la apaga. No cambia lo que se manda a la sala.
- **Saltos y pases, con la jugabilidad PdP:** cuando llega lo que hicieron los demás de verdad, ellos y la pelota se deslizan a su sitio en unas centésimas en vez de aparecer de golpe. Eso solo cambia lo que ves. Además, la tecla de patear cuenta como pulsada al menos dos fotogramas y, en los toques de 100 ms o más, se suelta un poco más tarde: la cuarta parte de la extrapolación, con un máximo de 50 ms. Así no se queda a medias un pase por poco. Esto sí llega a la sala. No mira dónde está la pelota ni patea por ti: es como mantener la tecla un poco más.
- **Fakes:** funcionan como en HaxBall, con la misma tecla de patear. Un toque de menos de 100 ms se manda tal cual, para que el amago no acabe en patada. Con el modo Experimental, quien amaga deja una estela de tres cintas de luz.
- **Repetición y clips:** en Ajustes → Partida. Al marcar se repite la jugada en una esquina o a toda pantalla, lo que dure la celebración; con muñecos se ve desde la banda. Los clips son replays `.hbr2` de los últimos segundos de cada gol: los tuyos, todos o ninguno. Salen en Análisis → Clips y se quedan los 200 más nuevos.
- **Letras:** en Ajustes → Letras se eligen la fuente, el tamaño, el color y el contorno de nombres, números y chat. Cada skin y el marcador pueden llevar las suyas. Las que no trae el programa se leen de Windows y no se copian.
- **Discord:** si está abierto, tu perfil enseña la sala, el mapa, el marcador, tu equipo y cuánta gente hay, con un botón para entrar. De una sala que no sale en la lista o pide contraseña no se dice ni el nombre ni el enlace. Nunca se dice quién más juega. Se apaga en Ajustes → Partida.
- **Piloto automático:** en Ajustes → Rendimiento. Si los FPS caen de forma sostenida, quita sombras, luces y resolución, por ese orden, y los devuelve después. No cambia lo elegido en Ajustes. Si no sirve de nada, lo devuelve todo.
- **Revisión del PC:** en el mismo sitio, la tarjeta gráfica en uso, los FPS, el plan de energía y la conexión. El plan solo cambia al pulsar su botón, y vuelve al anterior al cerrar o, si el programa se cerró mal, al abrirlo.
- **Ajustes:** en `%APPDATA%\haxball-cliente`.
- **Claves:** cada perfil tiene la suya, que es lo que las salas usan para reconocerte. Las guarda cifradas el Administrador de credenciales de Windows, con el nombre `haxball-cliente`. Para usar la de la web, crea un perfil nuevo y pégala.
- **Grabaciones:** en `Documentos\HaxBall`. Se puede grabar a mano o todas las partidas; las automáticas de menos de 30 segundos se descartan.
- **Captcha:** si una sala lo pide, se abre la página oficial en una ventana aparte. Lo resuelve el jugador; el programa solo recoge el permiso que da la página. Hace falta WebView2, que ya viene con Windows 11.

## Marcador, estadios y skins

Se eligen en **Marcador**, **Estadios** y **Skins**, en los dos menús. Mientras no elijas nada, todo se ve como siempre.

- **Marcador:** uno propio, Central, y dieciséis al estilo de las ligas, dibujados desde cero y sin logotipos. Se cambian los nombres de los equipos, los colores, el tamaño, el sitio y si el reloj cuenta lo jugado o lo que queda. Con cualquiera de ellos, el aviso de gol dice quién marcó y quién asistió. Sale de los últimos toques: si fue en contra o no está claro, nombra solo al equipo.
- **Estadios:** gradas, público, focos y porterías en 3D alrededor de cualquier mapa, con los gráficos en Experimental. Hay uno propio y diez al estilo de Camp Nou, Bernabéu, Wembley, Old Trafford, Múnich, Dortmund, San Siro, Maracaná, Bombonera y Azteca, dibujados desde cero, sin fotos ni escudos y sin relación con los clubes ni con sus dueños. En la partida se quita lo que quedaría entre la cámara y el campo; mientras nadie juega, la cámara da una vuelta por fuera. Pide más a la gráfica que los otros modos. Si la tarjeta no puede, se juega con la vista de siempre.
- **Muñecos y cámaras:** con el estadio encendido, los jugadores pueden ser muñecos con cuerpo, camiseta, dorsal y botas. Corren según la velocidad, patean, amagan y celebran. El círculo del suelo mide lo mismo que el disco, que es con lo que se juega. Hay cinco cámaras: Clásica, Televisión, A pie de campo, Detrás de tu jugador y Primera persona. En las dos últimas las teclas giran con la cámara, y se puede apagar. Las que no enseñan todo el campo llevan un minimapa. Si el mapa limita lo que se ve, ninguna cámara enseña más que la clásica.
- **Calidad:** Ligera, Media o Máxima. Cambia la resolución por dentro, las sombras, el césped, el público y el detalle de los muñecos.
- **Skins:** camisetas, materiales, escudos o una imagen tuya en PNG o JPG, con colores y número. Solo las ves tú: a la sala no se le manda nada. El borde de la ficha conserva el color del equipo.
- **Equipos:** apagado de serie, viste también a los dos equipos. Si la sala pone camisetas o avatares, manda la sala, salvo que enciendas «Mostrar mis skins siempre».

La imagen se recorta por el centro y se guarda reducida como `skin.png` junto a los ajustes. La original no se toca.

## Música

Se abre desde **Música**, en los dos menús. Maneja lo que ya suena en tu PC, sin cuentas ni contraseñas, y pone canciones tuyas.

- **Suena ahora:** la canción de Spotify, el navegador u otro programa que use los controles multimedia de Windows, con su portada, su tiempo, los botones y el volumen de ese programa. Si suenan varios a la vez, sigue con el que ya estaba.
- **Tu carpeta:** MP3, OGG, FLAC y WAV, hasta 2000 canciones. Un archivo que no se puede leer se salta. Al poner una canción tuya se pausa lo demás, y al revés.
- **En la partida:** al cambiar de canción sale un aviso al lado del chat. Se puede dejar siempre o quitar. Con Esc salen los botones.
- **En los goles** baja el programa que suena, y después vuelve a como estaba. Si el cliente se cierra mal en ese momento, lo devuelve al abrirse. Se apaga en Música → En la partida.
- **Teclas:** se cambian en Música → Teclas. Si ya usabas alguna para jugar, la conserva el juego.

## Análisis

Se abre desde **Análisis**, en los dos menús. Los replays se leen donde están, sin copiarlos, y nada sale de tu PC.

- **Partidas:** las tuyas o todas, con buscador por mapa, sala o jugador. Al abrir una se ve la repetición, con los goles marcados en la barra del tiempo, y las cifras, el mapa de calor y los consejos de cada jugador. Pulsar una jugada lleva a cinco segundos antes.
- **Evolución y Consejos:** comparan partidas del mismo mapa y tamaño, de 3 minutos o más. Solo hablan de tendencia a partir de 5 partidas.
- **Abrir replay:** archivos o carpetas (sin subcarpetas), también arrastrándolos a la ventana. Tus grabaciones se miran siempre. Aquí se añaden los otros nicks con los que juegas.
- **Incompletas:** si a un replay le falta el principio o el final de la partida, no se dice quién ganó.
- **Lo calculado** se guarda en `%APPDATA%\haxball-cliente\analisis.json`. Si lo borras, se vuelve a calcular. Mientras juegas, el cálculo espera.

| Tecla en la repetición | Acción |
|---|---|
| Espacio o clic | Pausar o seguir |
| ← → | Saltar 5 segundos |
| Rueda | Acercar o alejar |
| Doble clic | Ampliar a toda la ventana, o reducir |

## Crear una sala

El botón **Crear sala** pide nombre, contraseña, plazas y si sale en la lista pública. HaxBall exige un captcha para crear salas: se abre su página oficial en una ventana, lo resuelves y la sala se abre sola. El permiso no se guarda al cerrar el programa.

La sala vive en tu PC. Si cierras el programa, se cierra para todos; minimizarlo no la afecta. Si se cae el servidor de HaxBall, los de dentro siguen jugando y el programa reintenta anunciarla.

Todo se administra en el menú de Esc, y también vale en salas ajenas donde seas administrador:

- **Jugadores:** arrástralos de una columna a otra, o haz clic en su nombre para cambiarlos de equipo, hacerlos administradores, expulsarlos o vetarlos.
- **Partida:** límites de tiempo y goles, mapa, empezar, pausar y parar. Los límites y el mapa solo cambian con la partida parada.
- **Mapas:** los oficiales y los `.hbs` de `Documentos\HaxBall\Mapas`. También puedes elegir otro archivo o soltarlo sobre la ventana. Un mapa dañado se rechaza diciendo por qué.

| Comando | Quién | Qué hace |
|---|---|---|
| `/colors red 60 FFFFFF E56E56 AA3322`, `/colors red clear` | Administradores | Colores del equipo: ángulo, texto y hasta tres franjas |
| `/kick_ratelimit 2 0 1` | Administradores | Límite de patadas seguidas |
| `/set_password clave`, `/clear_password` | Quien creó la sala | Contraseña |
| `/recaptcha on`, `/recaptcha off` | Quien creó la sala | Pedir captcha para entrar |
| `/clear_bans` | Quien creó la sala | Perdonar los vetos |

## Traducir

En el código los textos van en español, dentro de `t("…")` o `tr!("…", …)`. `idiomas/src/textos.txt` los lleva de tres en tres: español, inglés y portugués. `cargo test -p idiomas` avisa si falta o sobra alguno. Los registros de fallos se quedan en español.

## Crear el instalador y el ZIP

Hacen falta Node.js y [NSIS 3](https://nsis.sourceforge.io):

```powershell
powershell -ExecutionPolicy Bypass -File cliente/empaquetar/empaquetar.ps1
```

Deja en `cliente/salida` el instalador, el ZIP y `SHA256SUMS.txt`. Para publicar una versión se cambia el número en `cliente/Cargo.toml` y se sube una etiqueta como `v1.0.0`: [GitHub](../.github/workflows/publicar.yml) hace las pruebas, crea los archivos, firma de dónde salieron y deja la versión en borrador.

## Probar la conexión sin salir de este PC

Con `npm install` hecho, estas pruebas abren salas locales, unas con node-haxball de anfitrión y otras con el cliente:

```sh
cargo test --manifest-path cliente/Cargo.toml -p red -- --ignored
```

`MINUTOS=30` alarga la prueba `media_hora`. Para ver la ventana en una sala local, con bots, retraso y pérdida de paquetes:

```sh
node cliente/arbitro/sala.mjs --puerto 9000 --mapa 3 --retraso 40 --perdida 0.02
cliente/target/release/pdp-haxapp.exe --prueba 9000
```

Para probar una sala creada con la app, con siete bots y mala conexión:

```sh
node cliente/arbitro/servidor.mjs --puerto 9000 --retraso 50 --perdida 0.03
cliente/target/release/pdp-haxapp.exe --prueba 9000 --crear
node cliente/arbitro/jugadores.mjs 9000 --cuantos 7
```

Para buscar desincronizaciones hay una sala en la que pasa de todo a la vez, con los mapas `.hbs` de una carpeta. `TRUCOS` limita qué pasa, `CORTES` corta la red esos milisegundos cada cinco segundos y `SEGUNDOS` alarga la prueba:

```sh
MAPAS=carpeta cargo test --manifest-path cliente/Cargo.toml -p red --test sala -- --ignored agitada
```

Con `--permiso`, ese servidor exige el permiso de HaxBall y una página local lo da. Con `--captcha`, la sala lo exige y una página local hace de oficial. En este modo no se leen ni se guardan ajustes ni claves, y las grabaciones van a la carpeta temporal.

Si se añaden segundos al final (`--prueba 9000 60`), pulsa teclas sola, escribe las medidas y se cierra.

## Comparar replays propios con node-haxball

Con `npm install` hecho y una carpeta `huellas` ya creada:

```sh
node cliente/arbitro/huellas.mjs huellas partida.hbr2
cargo run --release --manifest-path cliente/Cargo.toml --bin reproducir -- --comparar huellas partida.hbr2
```

Las cifras del análisis se comparan igual, con las del analizador de `src/core`. La carpeta `cifras` lleva nombres de jugadores:

```sh
node cliente/arbitro/analisis.mjs cifras partida.hbr2
cargo run --release --manifest-path cliente/Cargo.toml --bin analizar -- --comparar cifras partida.hbr2
```

Si se cambia `escenas.mjs`, hay que regenerar las pruebas:

```sh
node cliente/arbitro/escenas.mjs cliente/pruebas
node cliente/arbitro/huellas.mjs cliente/pruebas cliente/pruebas/*.hbr2
node cliente/arbitro/analisis.mjs cliente/pruebas/cifras cliente/pruebas/*.hbr2
```
