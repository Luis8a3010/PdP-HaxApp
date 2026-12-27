# Aspecto clásico completo

Diseño y plan en uno. Parte de los [bocetos](../bocetos/2026-12-27-graficos-y-menus.html) que Luis revisó.

## Lo que decidió Luis

- Primero, el clásico completo: partida y menús. El menú mejorado se rehace como boceto y se construye después.
- Los tres modos se pueden personalizar, y solo desde Ajustes: nada de eso aparece en la partida.
- El chat, tan simple como en HaxBall.

## Diseño

- **Modos.** `look.rs` tiene el modo (Clásico, Ligero) y un aspecto por modo: césped, franjas, colores de los equipos, aro propio, nombres, avatares, colores de la sala, aviso de quien escribe y flechas hacia lo que queda fuera. Cada modo recuerda lo suyo y puede volver a como viene. El Experimental se añadirá aquí con sus controles; hasta entonces no se enseña.
- **Partida clásica.** Franjas en diagonal dentro de la cancha y color del mapa fuera. Hockey con el centro discontinuo y las líneas de cada equipo. Aro de 25 unidades. Flechas para la pelota y los jugadores que no se ven. En pausa, casi en gris.
- **Marcador.** Barra de 35 puntos pegada arriba, con "TIEMPO EXTRA". Los rótulos entran en dos líneas desde los lados.
- **Chat.** Flota sobre la cancha, centrado, 800 puntos como mucho y al 80 % de opacidad. Texto blanco, avisos en verde agua, menciones en negrita y anuncios con una raya roja. Sin letrero dentro de la caja. Enter o Tab para escribir. La cancha ocupa toda la ventana y la cámara cuenta con lo que tapa.
- **Menús.** Franjas de fondo y un cuadro oscuro con la raya roja. Salas: tabla a la izquierda, botones a la derecha, filtros abajo. Sala: herramientas, tres columnas, límites, estadio y botones de partida. Ajustes por pestañas. Se conservan las favoritas, la búsqueda, el orden y el enlace.

Enfoques descartados: duplicar los menús actuales para guardar ambos (el actual es el que no convence) y copiar las imágenes del juego (son suyas; las texturas se dibujan aquí).

## Pasos

1. Ajustes: modo, aspectos y opciones del chat, con ida y vuelta y archivos dañados.
2. `field.rs`: franjas recortadas a la cancha, hockey, flechas y aspecto. `hud.rs`: marcador, rótulos y pausa.
3. Chat y cámara: qué parte queda visible.
4. Menús: tema, salas, sala, ajustes y diálogos.
5. En pantalla: partida real en sala local, hockey, pausa, gol, ventana de 640 por 420 y ajustes. Rendimiento igual que antes: 120 FPS y unos 12,6 ms de tecla a imagen.

Fallos que hay que mirar: mapas con medidas enormes o imposibles, césped sin tamaño, nombres larguísimos, ventana pequeña y mapas con límite de vista.

## Resultado

Hecho el 27 de diciembre de 2026, solo en local.

- Pruebas: 37 de la app, 17 del núcleo y 42 de la red. `clippy` sin avisos. La red y el núcleo no cambiaron.
- En pantalla, con una sala local y bots: sala como administrador, partida, hockey, goles de los dos equipos, pausa, chat, ajustes en vivo, mapas y contraseña. También a 640 por 420.
- La lista de salas se vio con la lista pública real. No se entró en ninguna sala ajena.
- Medidas con 40 ms de retraso y 2 % de pérdida: 119,9 FPS y 12,8 ms de tecla a imagen (antes 119,8 y 12,6). Memoria: 114 MB (antes 103). El programa ocupa 13,7 MB.
- Sin probar: una sala real de HaxBall, un PC modesto, el rótulo de fin de tiempo y las flechas en una partida (el cálculo de las flechas sí tiene prueba).
