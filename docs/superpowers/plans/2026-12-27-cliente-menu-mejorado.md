# Menú mejorado

Diseño y plan en uno. Es el [boceto](../bocetos/2026-12-27-graficos-y-menus.html) que Luis aprobó (Menú → Mejorado), como segundo menú. El clásico sigue siendo el que viene puesto.

## Diseño

- **Dónde se elige:** Ajustes → Pantalla → Menú: Clásico o Mejorado.
- **Portada:** una jugada en movimiento con luces, sombras y la red. Se mueve unos segundos al llegar y luego se queda quieta, para no gastar. El jugador del aro es quien usa el programa, con su nick y su avatar.
- **Última sala:** se recuerda al salir de una sala ajena donde se llegó a entrar. Se busca en la lista por su identificador y, si cambió, por su nombre. Sin última sala, se propone la más cercana con gente, sitio y sin contraseña.
- **Tarjetas:** nombre, distancia, país, contraseña y una ficha por plaza. Un clic la elige y enseña "Entrar"; dos entran. Se dibujan solo las que se ven.
- **Filtros:** buscar, con sitio, sin clave, favoritas y orden. "Favoritas" no se guarda y no afecta al menú clásico, donde no se vería que está puesto.
- **Accesos:** Crear sala, Entrar por enlace y Grabaciones, que abre su carpeta.

Cambios respecto al boceto: Replays, Evolución y Entrenar no aparecen hasta que existan. En lugar de Entrenar va Grabaciones.

La vista de sala durante la partida es la misma con los dos menús.

## Pasos

1. Ajustes: menú y última sala, con ida y vuelta y archivos dañados.
2. `hero.rs`: la jugada y el fondo.
3. `lobby/better.rs`: reparto de la ventana, portada, tarjetas y accesos. El reparto se prueba de 640 por 420 a 3840 por 1600.
4. En pantalla: lista real, sin última sala, con ella, llena, cerrada, y ventana pequeña. El gasto en reposo no puede subir.

Fallos que hay que mirar: nombres larguísimos o repetidos, salas de 255 plazas, lista vacía o sin conexión.

## Resultado

Hecho el 27 de diciembre de 2026, solo en local.

- Pruebas: 47 de la app, 17 del núcleo y 42 de la red. `clippy` sin avisos.
- En pantalla, con la lista pública real: tarjetas, filtros, favoritas, orden, diálogos, ajustes, y ventanas de 640 por 420, 1100 por 720 y 1366 por 697. No se entró en ninguna sala ajena.
- Con una sala local: entrar, salir, verla en portada, volver a entrar, y que se caiga mientras se juega.
- Medidas con 40 ms de retraso y 2 % de pérdida: 119,8 FPS y 12,5 ms de tecla a imagen, igual que antes. Memoria: 107 MB jugando y 110 en el menú. Quieto, el menú gasta alrededor de un 1 % de un núcleo. El programa ocupa 13,8 MB.
- De paso: los huecos invisibles (U+3164) de nicks, salas y mensajes salían como cuadros vacíos. Ahora son espacios. Las banderas se quitan de los nombres de sala, porque Windows no trae su dibujo.
- Sin probar: una última sala que siga en la lista pública o esté llena (la búsqueda sí tiene prueba), abrir la carpeta de grabaciones desde la tarjeta y un PC modesto.
