# Cliente, paso 9: rendimiento, conexión, emoticonos y extrapolación

**Objetivo:** que el cliente aguante mejor un PC cargado y una red a saltos, y que los emoticonos y otros alfabetos se vean bien.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-app-completa-design.md`, «Rendimiento y conexión». Luis pidió además emoticonos en color y extrapolación hasta 1000 ms en Ajustes y en el chat. No se sube nada.

## Reglas

- Lo elegido en Ajustes no se cambia solo: los automáticos actúan por encima y se deshacen.
- La extrapolación sigue siendo solo lo que se ve. No da ventaja: a la sala no se le manda nada distinto por subirla.
- Windows solo se toca con un botón que dice qué cambia, sin permisos de administrador, y se deja como estaba al cerrar, también si el programa se cerró mal.
- Los emoticonos los dibuja Windows con su letra. No se incluye ninguna colección ajena.
- El texto de las salas no es de fiar: un signo hecho de cientos de piezas no puede gastar memoria ni tiempo.

## Tareas

1. **Extrapolación hasta 1000** en la barra de Ajustes y en `/extrapolation`. Prueba: valores límite. Medida: lo que cuesta calcular un segundo entero.
2. **Emoticonos en color** (`app/src/emoji.rs`) en lista, chat, nicks y avatares; y chino, japonés y coreano con las letras de Windows. Pruebas: sale en color, los compuestos ocupan un solo sitio, lo desmedido se rechaza.
3. **Piloto automático** (`app/src/pilot.rs`). Pruebas con tiempos inventados: baja con caídas sostenidas, no con un tirón suelto, y vuelve despacio sin ir y venir.
4. **Extrapolación automática** en `red/src/sync.rs`, según lo que varía el retraso. Prueba de sala con red mala, encendida y apagada: si no mejora, no se incluye.
5. **Revisión del PC** (`app/src/checkup.rs`): tarjeta gráfica, monitor, energía, cable o Wi-Fi y uso de la red.
6. **La prueba de sala que falla a veces:** encontrar la causa.
7. **Prueba en ventana y medidas** contra la versión anterior.

## Review Focus

- Emoticono como avatar, con borde y con skin puesta.
- Zoom continuo de la partida con muchos nicks con emoticonos.
- Monitor de 60, 144 o 240 Hz, FPS con límite y sin límite.
- Cerrar a la fuerza con el plan de energía cambiado.
- Cambiar la extrapolación automática en plena partida.

## Resultado

- **Emoticonos en color** en la lista de salas, nicks, avatares, chat y anuncios, con los dibujos del propio Windows. También se leen coreano, chino y japonés. Al escribirlos, Windows manda casi todos en dos mitades y `winit` las descartaba: ahora se juntan antes (`system::Typed`).
- **Extrapolación hasta 1000 ms** en Ajustes y en el chat. A 1000 no cuesta más que a 0.
- **Extrapolación automática:** con un ping que va y viene, el fallo de las teclas baja de 22 a 14 ms, en tres repeticiones de tres. Con pérdidas sueltas o buena red no hace nada. Viene apagada.
- **Piloto automático**, con carga provocada: en Experimental, de 73 a 86 FPS en la misma partida. En Clásico no ayuda, y lo devuelve todo. Bajar la resolución no sirvió en este PC. Viene encendido, porque mejora o no toca nada.
- **Contra el paso 8**, con 11 jugadores, 40 ms y 2 % de pérdida: 119 FPS y unos 12 ms de tecla a imagen en las dos. El programa pasa de 16,7 a 16,8 MB.
- **`ocho_jugadores_con_un_mapa_propio_y_mala_conexion`:** fallaba a veces porque un jugador simulado se rendía al entrar con pérdidas. Era de la prueba, no de la sala. Ahora reintenta.
- La memoria de más al abrir por primera vez un programa nuevo la reserva el controlador de NVIDIA. Pasa igual con versiones anteriores, y no la segunda vez.

Pendiente:

- El botón del plan de energía no se ha pulsado de verdad: cambia Windows y lo decide Luis. Cambiar, volver al cerrar y volver tras un cierre malo se probó con un plan simulado.
- El aviso de tarjeta integrada, en un PC con dos tarjetas, y el de Wi-Fi.
- Los emoticonos se probaron simulando lo que manda el panel de Windows, no con el panel. Pegarlos con Ctrl+V, sin probar.
- En algunas medidas una tecla suelta tarda de 2 a 4 segundos en verse. Pasa igual con el paso 8; falta saber si es la pausa tras un gol o la propia medida.
- Un PC modesto para probar el piloto automático (paso 11).
