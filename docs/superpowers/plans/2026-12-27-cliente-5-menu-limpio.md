# Paso 5: menú limpio y ajustes

Diseño y plan en uno. Sale de los [bocetos](../bocetos/2026-12-27-menu-limpio.html) y del [diseño de la app completa](../specs/2026-12-27-cliente-app-completa-design.md). Lo que decide Claude va con **(propuesta)**.

## Diseño

- **Menú principal:** Jugar, Grabaciones, Ajustes y Salir. Análisis, Skins, Marcador y Música no aparecen hasta que existan. Grabaciones guarda el sitio de Análisis y abre su carpeta.
- **Salir (propuesta):** es un apartado, y no la tecla Esc como en el boceto, para no cerrar el programa sin querer.
- **A la derecha:** en Jugar, la última sala o la más cercana con gente, con su botón. En Grabaciones, cuántas hay y la opción de grabar todas. En Ajustes, lo que hay puesto.
- **Dentro de Jugar:** Salas, Favoritas, Crear sala y Con enlace. La sala elegida se ve a la derecha.
- **Ajustes:** Rendimiento, Conexión, Gráficos, Pantalla, Chat, Sonido, Teclas, Partida y Perfil. Rendimiento y Conexión reúnen lo que ya existía; lo nuevo llega en el paso 9. Los mismos controles se usan dentro de la partida.
- **Teclado:** flechas, Enter y Esc. El ratón hace lo mismo.
- **Fondo:** una imagen que dibuja y difumina la propia app. Tras salir de una partida, es un momento de esa partida.
- **Tamaño (propuesta):** en ventanas grandes todo crece hasta el doble, para no quedar en una esquina.
- **Menú clásico:** sigue en Ajustes → Pantalla. El mejorado se retira. Todos ven el nuevo la primera vez, porque no se puede saber quién eligió el clásico y quién lo tenía de serie.
- **Último ping (propuesta):** se guarda solo el de la última sala.

## Pasos

1. Letras, fondo y piezas comunes: títulos, opciones, interruptores, barras y botones.
2. Menú principal y Jugar.
3. Ajustes, desde el menú y dentro de la partida.
4. Retirar el menú mejorado.
5. Probar en ventana y medir.

Fallos que hay que mirar: ventana de 640 por 420, pantallas anchas, nombres larguísimos, sin conexión, lista vacía, sala llena o cerrada, Enter mantenido y teclas que se escapan de una caja de texto.

## Resultado (27 de diciembre de 2026)

Hecho y probado en ventana, con la lista pública real y con una sala local. No se entró en salas ajenas.

| | Antes | Ahora | Límite |
|---|---|---|---|
| Imágenes por segundo, monitor de 120 Hz | 119,8 | 119,6 | |
| De la tecla a la imagen | 12,5 ms | 12,2 ms en Clásico, 12,7 ms en Experimental | |
| Memoria jugando | 107 MB | 104 MB | 150 MB |
| Memoria en el menú | 110 MB | 110 MB | 150 MB |
| Menú quieto | 1 % de un núcleo | menos de 0,1 % | |
| Hasta que sale la ventana | | 0,9 s | 2 s |
| Programa | 13,8 MB | 15 MB | 40 MB |

- **Tamaños vistos:** 640 por 420, 1100 por 720, 1280 por 720, 1920 por 1080 y 2560 por 1080.
- **Cambios sobre el plan:** la ventana se abre a 1280 por 720, porque por debajo de 1200 de ancho no cabe el detalle de la sala. En ese caso, el botón Entrar sale en la propia fila.
- **Fallos encontrados y corregidos:** la caja del enlace no soltaba el teclado y Esc no volvía. Sin conexión, el menú decía que la última sala ya no estaba en la lista.
- **Sin probar en ventana:** abrir una sala propia desde el apartado nuevo, y entrar en una sala llena o cerrada. El camino hasta la sala es el mismo de antes.
