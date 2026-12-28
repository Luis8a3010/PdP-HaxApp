# Diseño: la app completa (menú, análisis, skins, marcadores, música y rendimiento)

- Fecha: 2026-12-27
- Estado: aprobado por Luis, con el aspecto de los [bocetos del menú limpio](../bocetos/2026-12-27-menu-limpio.html). Hechos los pasos 5, 6, [7](../plans/2026-12-27-cliente-7-pantallas-analisis.md), [8](../plans/2026-12-27-cliente-8-marcadores-y-skins.md), [9](../plans/2026-12-27-cliente-9-rendimiento-y-conexion.md) y [10](../plans/2026-12-27-cliente-10-musica.md).
- Continúa a: [cliente en Rust](2026-12-27-cliente-rust-design.md). Sustituye sus pasos 5 y 6, y mete la música, que allí quedaba fuera.

## Intención

Una sola app para jugar y analizar, con aspecto propio, que no parezca infantil ni hecha con plantilla. Que ayude a cada uno a sacar más FPS y a sufrir menos por la conexión.

## Lo que sería un fracaso

- Perder fluidez o ligereza por el aspecto nuevo.
- Enseñar cifras inventadas o que no se puedan explicar.
- Que la app toque Windows sin permiso o no lo deje como estaba.
- Prometer algo imposible: bajar el ping físico o que otros vean la skin.

## Diferencias entre los bocetos y lo que se puede hacer

Los datos de los bocetos son de ejemplo. Al compararlos con el código salió esto:

| En el boceto | En la realidad | Qué se hará (propuesta) |
|---|---|---|
| Ping de cada sala en la lista | La lista de HaxBall solo trae el lugar. El ping se conoce al entrar | Distancia en km y, si ya se jugó ahí, el último ping medido, dicho así |
| Ping junto al nick en el menú | Sin sala no hay ping | Solo se ve durante la partida; en el menú, el perfil |
| "Tu última partida" y "Partidas anteriores" | Solo existe lo grabado, y grabar todo viene apagado | Se ofrece encenderlo la primera vez. Sin partidas, el panel explica cómo tenerlas |
| Acierto de pases en % | El analizador cuenta pases y pérdidas, no pases intentados | Pases buenos entre pases buenos y pérdidas, con esa explicación a la vista |
| Recorrido en km | No se mide, y HaxBall no tiene metros | Distancia en largos de cancha |
| Consejos de ejemplo | Hay cinco reglas comprobadas | Se usan esas cinco. Una nueva necesita antes sus pruebas |
| Fondo con una jugada | Hace falta una imagen | Un momento de la última partida. Si no hay, una jugada dibujada por la app |

## Aspecto

- **Sin cajas:** los apartados son texto grande sobre la cancha. El elegido crece y se pone blanco; los demás quedan apagados. Las listas no llevan recuadros ni líneas, y los botones son redondeados.
- **Reparto:** en el menú principal, los apartados a la izquierda y lo del elegido a la derecha. Dentro de cada uno, opciones, contenido y detalle.
- **Fondo:** se dibuja y difumina una vez, y queda como imagen fija. No se vuelve a calcular en cada fotograma.
- **Letra:** Archivo ancha en los títulos y Schibsted Grotesk en los textos, las dos con licencia OFL 1.1; se incluyen sus avisos. Los signos que no tenga usan la letra actual.
- **Color:** la acción principal es blanca y lo encendido, rojo. Victoria y derrota llevan siempre la palabra, no solo el color.
- **Ventana pequeña:** desde 640 por 420. Primero se esconde el detalle de la derecha y después las opciones pasan a una fila arriba.
- **Menús anteriores (propuesta):** este pasa a ser el que viene puesto. El clásico sigue en Ajustes y el "mejorado" se retira.

## Pantallas

| Pantalla | Contenido |
|---|---|
| Jugar | Salas, buscar, filtros, favoritas, crear, entrar con enlace; última partida, consejo y anteriores |
| Tus partidas | Evolución de una medida, historial y qué mejorar. Abrir un replay o una carpeta |
| Una partida | Replay con goles en la barra de tiempo, velocidad, tablas, mapa de calor, momentos y consejos |
| Skins | Camisetas, materiales, escudos e imagen propia; colores y número |
| Marcador | Propios y de estilo de ligas; nombres, colores, sitio, tamaño y anuncio de gol |
| Música | Lo que suena en Windows y una carpeta propia |
| Ajustes | Rendimiento, Conexión, Gráficos, Pantalla, Chat, Sonido, Teclas, Partida y Perfil |

La partida con marcador y skins se enseñó en boceto antes del paso 8: Luis eligió llevar puesta solo la suya, y vestir a los dos equipos como ajuste apagado. La música en la partida también se enseñó antes de programarla: eligió ver solo el aviso al cambiar de canción, y que baje en los goles. El chat sigue siendo sencillo, como el del HaxBall original.

## Decisiones por zona (propuesta)

### Análisis

- Pieza nueva, `cliente/analisis`, sin ventana ni red. Lleva a Rust las estadísticas, las cinco reglas y la evolución de `src/core`.
- Árbitro: el analizador actual. Mismas cifras en los 67 replays de Luis. Los replays no se suben.
- Trabaja en un hilo aparte y guarda un resumen por replay, para no repetir el cálculo.
- Un replay dañado se marca en la lista y no detiene a los demás.
- Con pocas partidas no se afirma que alguien mejora o empeora: se conserva la prueba estadística actual.

### Rendimiento y conexión

- **Piloto automático:** si los FPS caen de forma sostenida, quita efectos por pasos: estela, sombras, luces, resolución. Los devuelve despacio, para que no parpadee. Nunca cambia lo elegido en Ajustes, y apunta lo que hizo.
- **Extrapolación automática:** se mueve poco a poco según el ping y sus saltos, dentro del límite actual. Se puede apagar.
- **Revisión:** tarjeta gráfica en uso, FPS frente al monitor, plan de energía, Wi-Fi o cable y uso de la red.
- **Cambios en Windows:** solo con un botón, diciendo qué cambia. El plan de energía vuelve al anterior al cerrar y, si la app se cerró mal, al abrirla de nuevo. Nada que pida permisos de administrador.
- No se cierran programas ajenos, no se toca el registro para "acelerar la red" y no se promete menos ping.

### Skins

- Las ve solo quien las usa. A los demás les llega el avatar normal de HaxBall, de dos caracteres.
- El borde conserva el color del equipo. Si la sala pone un avatar o colores, manda la sala salvo que Luis elija otra cosa.
- Imagen propia: PNG o JPG, con límite de tamaño, reducida y guardada como copia.

### Marcadores

- Uno propio, Central, y los dieciséis de estilo de ligas de los bocetos. El luminoso, las chapas y la cinta que se dibujaron antes solo entran si Luis los pide. Dibujo nuestro, sin logotipos, escudos ni tipografías de las ligas.
- Libertadores, Mundial y liga de Ecuador esperan capturas de Luis.
- El nombre de quien marca sale del último toque. Si no está claro, se anuncia solo el equipo.

### Música

- Se maneja lo que ya suena con los controles multimedia de Windows: título, portada, pausa y siguiente. Sin iniciar sesión ni guardar cuentas.
- Se descarta meter Spotify dentro por ahora: exige Premium y limita a 5 personas las apps sin aprobar.
- Bajar el volumen en los goles afecta solo al programa que suena, y se restaura siempre.
- Carpeta propia: MP3, OGG, FLAC y WAV. Un archivo que no se pueda leer se salta.
- Si no hay nada sonando, la pantalla lo dice y ofrece la carpeta.

## Orden de trabajo

Cada paso tiene su plan, se prueba y se detiene para que Luis lo revise.

| Paso | Resultado | Se da por bueno cuando |
|---|---|---|
| 5. Menú y ajustes nuevos | El menú limpio con Jugar y todas las secciones de Ajustes. Lo que aún no exista no aparece | Todo lo que hoy se puede hacer sigue ahí, y FPS, memoria y arranque no empeoran |
| 6. Cálculo del análisis | `cliente/analisis`, sin pantallas | Mismas cifras que el analizador actual en los 67 replays |
| 7. Pantallas de análisis | Tus partidas, Una partida y el resumen en Jugar | Luis abre sus replays y encuentra lo que echaba en falta |
| 8. Marcadores y skins | Las dos pantallas y la partida con ellos puestos | Una partida local completa con cada marcador, sin perder FPS |
| 9. Rendimiento y conexión | Piloto automático, extrapolación automática y revisión del PC | Con carga y red malas provocadas, mejora frente a tenerlo apagado; Windows queda como estaba |
| 10. Música | Controles, aviso y carpeta | Funciona con Spotify y con un navegador, y no quita FPS |
| 11. Entrega (hecho en parte) | Tres idiomas, nombre PdP HaxApp, instalador y ZIP portable. Falta retirar la app de Electron | Funciona en un Windows limpio y en un PC modesto (sin probar) |

El 7 necesita el 6. Los pasos 8, 9 y 10 solo necesitan el 5, así que Luis puede cambiar su orden.

## Límites que se miden en cada paso

| Medida | Límite | Última medida |
|---|---|---|
| Programa | Menos de 40 MB | 13,8 MB |
| Memoria en partida | Menos de 150 MB | 107 MB |
| Menú quieto | Alrededor de un 1 % de un núcleo | 1 % |
| Tecla a imagen | No empeora | 12,5 ms |

## Reglas que siguen

- Sin ventajas de juego. El captcha lo resuelve siempre la persona.
- Las pruebas automáticas usan salas propias y locales.
- Nada de lo que llega de una sala, lista o archivo se da por bueno sin comprobarlo.
- Replays, grabaciones y claves no salen del PC.

## Riesgos

| Riesgo | Qué se hace |
|---|---|
| El fondo resta lectura o cuesta en gráficos integrados | Es una sola imagen quieta; se comprueba en el paso 5 |
| Las cifras no coinciden al pasar a Rust | Se descubre en el paso 6, antes de hacer las pantallas |
| El piloto automático molesta más de lo que ayuda | Se compara con él apagado; si no mejora, no viene encendido |
| Algún reproductor no informa a Windows | La pantalla lo explica y queda la carpeta |
| No hay un PC modesto para probar | Se necesita uno antes del paso 11 |
