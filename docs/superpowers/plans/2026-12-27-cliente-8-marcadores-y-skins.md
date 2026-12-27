# Cliente, paso 8: marcadores y skins - Plan de implementación

**Goal:** Elegir marcador y skin en el menú y jugar con ellos puestos.

**Architecture:** `board` sabe cómo es cada marcador (tablas de celdas) y lo dibuja; `skin` pinta cada diseño en una textura pequeña, una sola vez, y la partida solo la coloca. `dresser` son las dos pantallas del menú. Quién marca lo decide `red`, con los toques de la partida confirmada.

**Tech Stack:** Rust, egui, `rfd` e `image` (ya estaba en el árbol de dependencias; se le añade leer JPG).

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-app-completa-design.md`. Aspecto: página «En la partida» y láminas «Dentro de Skins» y «Dentro de Marcador» de los bocetos.

Luis eligió: su camiseta puesta, y vestir a los dos equipos como ajuste apagado. No se sube nada.

## Reglas para todo el paso

- Las skins solo cambian lo que ve quien las usa. A la sala no se le manda nada nuevo.
- El borde de la ficha lleva siempre el color del equipo.
- Si la sala pone camisetas o avatares, manda la sala, salvo que Luis encienda lo contrario.
- El goleador sale de los toques. Si no está claro, se anuncia solo el equipo.
- Dibujo nuestro: sin logotipos, escudos ni tipografías de las ligas. La letra estrecha es la Archivo que ya va en el programa.
- La imagen propia se lee con límites, se recorta y reduce, y se guarda como copia. La original no se toca.

## Tareas

1. **Quién marca** (`red/src/scorer.rs`, `Notice::Goal { team, author }`). Pruebas: pase y gol, regate, desvío del rival, gol en contra, jugador que se fue, saque tras un gol.
2. **Skins** (`app/src/skin.rs`). Pruebas: cada diseño llena el disco y es distinto de los demás, la imagen propia se recorta y se limita, archivos falsos.
3. **Fichas con skin** en `field` y `field/depth`. Pruebas: quién lleva qué, según sala, equipo y ajustes.
4. **Marcadores** (`app/src/board.rs`) y aviso de gol en `hud`. Pruebas: ninguna celda se pisa ni se sale, y todo se lee sobre su fondo.
5. **Ajustes guardados**: `skin` y `marcador`. Prueba: ida y vuelta, y valores dañados.
6. **Pantallas** Skins y Marcador (`app/src/dresser.rs`), y su sitio en el menú principal y en el clásico.
7. **Prueba en ventana:** una partida local completa con cada marcador, y FPS, memoria y retraso contra lo de antes.

## Review Focus

- Nombres de sala y nicks larguísimos, vacíos o con símbolos raros dentro del marcador y del aviso.
- Marcadores de dos cifras, y reloj de más de una hora.
- Ventana pequeña: el marcador no tapa el botón Menú.
- Colores claros de equipo: el texto encima se sigue leyendo.
- Imagen enorme, cortada, girada por la cámara del móvil o que no es una imagen.

## Resultado

- **Mientras no se elija nada, todo sigue igual:** marcador «Por defecto» y ninguna skin.
- **Una partida local completa con cada uno de los 18 marcadores**, a dos goles, repartidas entre los tres modos y los tres sitios, con y sin equipos vestidos, y en dos de ellas con camisetas puestas por la sala.
- **Medidas** con 11 jugadores, 40 ms y 2 % de pérdida, contra la versión anterior: 119 FPS y unos 12 ms de tecla a imagen en las dos. Con marcador y los dos equipos vestidos, unos 111 MB jugando en Clásico, 6 MB más que antes.
- **Los diseños se pintan de uno en uno por imagen.** Los nueve materiales juntos tardaban un cuarto de segundo.
- **En ventana:** las dos pantallas a 1280×720 y 744×521, con teclado y ratón, desde el menú limpio y desde el clásico.

Pendiente:

- La primera vez que Windows abre un programa nuevo, el controlador de NVIDIA se queda con unos 60 MB más (170 en total). Las siguientes, no. Con la versión del paso 7 pasa igual. Mirarlo en el paso 9.
- El cuadro de Windows para elegir la imagen no se ha probado con el ratón. Leerla, recortarla y rechazar archivos falsos sí tiene pruebas.
- Libertadores, Mundial y liga de Ecuador: faltan las capturas de Luis.
- `ocho_jugadores_con_un_mapa_propio_y_mala_conexion` pasó esta vez, pero sigue pendiente del paso 9.
