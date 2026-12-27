# Diseño: cliente de HaxBall en Rust

- Fecha: 2026-12-27
- Estado: aprobado por Luis el 2026-12-27. Pasos 1 y 2 construidos; Luis entró en una sala real y dio el visto bueno. Pasos 3 y 4 construidos, pendientes de que los use; falta abrir la primera sala real. Los pasos 5 y 6, los replays dentro del cliente y la música siguen en el [diseño de la app completa](2026-12-27-cliente-app-completa-design.md).
- Continúa a: [analizador de replays](2026-12-26-analizador-replays-design.md), que sigue funcionando mientras tanto.

Lo marcado con **(propuesta)** lo decidió Claude y Luis puede cambiarlo.

## Intención

Luis quiere una app para jugar a HaxBall de manera completa, como los demás clientes: hecha desde 0, ligera para cualquier PC y, si es posible, en Rust. El analizador actual le parece pobre como producto final.

Ser ligero y nativo ya no distingue por sí solo: PandaRust, publicado en diciembre de 2026, también es un cliente en Rust. La diferencia buscada **(propuesta)** es reunir juego, replays y análisis en una sola app ligera.

## Objetivos

1. Entrar a salas públicas y privadas y jugar igual que en la web, sin desincronizarse.
2. Cubrir lo que se usa a diario en los demás clientes.
3. Gastar mucho menos que un cliente basado en navegador.
4. Grabar, ver y analizar partidas sin cambiar de programa.

## Fuera de esta versión

- macOS, Linux y móvil. El código no debe impedirlos, pero no se prueban.
- Plugins de terceros, música y exportación a vídeo.
- Cuentas propias, servidor propio o ranking.
- Compatibilidad con extensiones de navegador.

## Lo que sería un fracaso

- Que la pelota no esté donde la ven los demás.
- Dar ventaja: macros, patada automática, bots que juegan por ti, evasión de expulsiones o datos falsos de sala.
- Ser "ligero" sin haberlo medido.
- Quedarse a medias: peor que los clientes actuales y sin nada propio.

## Enfoques considerados

| Enfoque | A favor | En contra |
|---|---|---|
| **Rust propio (elegido por Luis)** | Ligero, propio y con el análisis dentro | El más largo |
| Partir de PandaRust (MIT) | Mucho hecho | Código muy nuevo de otra persona; no sería desde 0 |
| Ampliar la app de Electron | El más rápido | Seguiría siendo pesada |

"Desde 0" significa escribir nosotros la física, los replays, el protocolo, el dibujo y las pantallas. Para lo genérico (ventana, cifrado, WebRTC, sonido) se usan bibliotecas de Rust: reescribirlas solo añadiría fallos.

## Qué tendrá

| Zona | Contenido |
|---|---|
| Salas | Lista con búsqueda, filtros y orden por distancia o jugadores; favoritos; entrar por enlace; contraseña |
| Partido | Cancha, marcador, chat, equipos, ping, cámara y zoom, avatares, sonidos, extrapolación |
| Sala propia | Crear, administrar, mover jugadores, expulsar, cargar mapas `.hbs`, límites de goles y tiempo |
| Perfiles | Nick, avatar y clave de identidad de cada uno |
| Ajustes | Teclas, FPS, pantalla completa, resolución, volumen, atajos de chat |
| Replays | Grabar, abrir `.hbr2`, saltar en el tiempo y cambiar la velocidad |
| Análisis | Lo que ya hace el analizador, y un resumen al terminar cada partida |

```text
+---------------------------------------------------------------+
|  Jugar | Replays | Evolución | Ajustes           Luih  v       |
+---------------------------------------------------------------+
|  Buscar [__________]   [x] Con sitio   [ ] Sin contraseña      |
|  *  RSR 4v4 | Entrenamiento        7/12   CO    45 km          |
|     Real Soccer x11               19/24   AR  4200 km          |
|                                                                |
|  [ Entrar por enlace ]                       [ Crear sala ]    |
+---------------------------------------------------------------+
```

El aspecto definitivo se decide con Luis viendo pantallas reales, a partir del paso 3.

## Cómo se construye (propuesta)

Un espacio de trabajo de Rust en `cliente/`, dentro de este mismo repositorio. La app de Electron no se toca hasta que el cliente la sustituya.

| Pieza | Responsabilidad | Depende de |
|---|---|---|
| `nucleo` | Física, mapas, reglas y estado de la sala. Sin red, ventana ni reloj | nada propio |
| `replays` | Leer y escribir `.hbr2` | `nucleo` |
| `red` | Lista de salas, conexión, mensajes, sincronía y grabación | `nucleo`, `replays` |
| `analisis` | Estadísticas, consejos y evolución | `nucleo`, `replays` |
| `app` | Ventana, dibujo, interfaz, sonido y ajustes | todas |

| Necesidad | Elección | Motivo | Se confirma en |
|---|---|---|---|
| Ventana y dibujo | `winit` y OpenGL 3.3 | Funciona en PC antiguos sin un motor de juego completo | Paso 2 |
| Interfaz | `egui` | Texto, listas y formularios sin navegador | Paso 2 |
| WebRTC | `str0m`, solo canales de datos | Pequeña y en Rust. Alternativa: `webrtc-rs` | Paso 2 |
| Captcha | Ventana WebView2 temporal | Ya viene con Windows 11 y casi todos los Windows 10 | Paso 3 |

La red y la simulación van en hilos distintos del dibujo: una bajada de FPS no debe retrasar las teclas.

### Física exacta

HaxBall envía sobre todo las teclas pulsadas, y cada PC calcula el resto. Una diferencia mínima crece hasta mostrar otra partida, así que "parecido" no sirve. La física usa números de 64 bits, el mismo orden de operaciones que el original y funciones trigonométricas que no cambien según el PC.

node-haxball sirve de árbitro: se reproduce cada replay con los dos y se comparan las posiciones fotograma a fotograma. En node-haxball la trigonometría solo aparece al preparar los tramos curvos del mapa, lo que reduce ese riesgo. Los 67 replays suman 4,6 millones de fotogramas, unas 21 horas, casi todas de Real Soccer. Los mapas y las funciones que no aparecen en ellos se prueban con escenas propias.

### Identidad

HaxBall reconoce a cada jugador por una clave privada, y muchas salas la usan para el registro. Quien tenga la clave puede hacerse pasar por su dueño.

- Se guarda cifrada con la cuenta de Windows y nunca aparece en registros ni errores.
- Solo se usa para identificarse ante una sala, como en la web.
- Luis podrá traer la suya pegándola en Ajustes; la app no la busca en otros programas.

### Captcha

Algunas salas, y la creación de salas, piden captcha. Se abre la página oficial en una ventana pequeña, lo resuelve el usuario y la ventana se cierra. La app nunca intenta resolverlo ni evitarlo.

## Fallos y casos especiales

- **Desincronización:** se comprueba con el mecanismo del propio protocolo. Si ocurre, se avisa y se guarda un registro local sin chat ni claves.
- **Sala llena, contraseña incorrecta, expulsión o versión distinta:** un mensaje claro y vuelta a la lista.
- **Se corta la conexión:** se conserva la grabación hasta ese momento y se ofrece volver a entrar.
- **Mapa dañado o mensaje no válido:** se rechaza sin cerrar la app. Todo lo que llega de una sala se trata como no fiable y con límites de tamaño.
- **El PC no tiene OpenGL 3.3 o WebView2:** se explica qué falta. Sin WebView2 solo se pierden las salas con captcha.

## Qué significa "ligero" (propuesta)

Se mide en el mismo PC, sala y mapa contra HaxBall Client 0.5.0 y HaxBall Zero, los que Luis ya tiene.

| Medida | Objetivo | Referencia |
|---|---|---|
| Tamaño del programa | Menos de 40 MB | 163 y 130 MB |
| Memoria en partida | Menos de 150 MB | Por medir |
| Arranque | Menos de 2 s | Por medir |
| FPS | Al menos los del monitor, sin tirones | Por medir |
| Retraso de tecla a pantalla | No mayor que el del mejor de los dos | Por medir |

El PC de Luis tiene una RTX 5060, así que no demuestra nada sobre equipos modestos. Antes de publicar hace falta probar en uno con gráficos integrados.

## Pasos

| Paso | Resultado | Se da por bueno cuando |
|---|---|---|
| 1. Física y replays | Programa sin ventana que reproduce `.hbr2` | Los 67 replays dan las mismas posiciones y goles que node-haxball |
| 2. Entrar y jugar | Ventana mínima: entrar por enlace, moverse y patear | Media hora en una sala propia sin desincronizarse, y las medidas anteriores hechas |
| **Decisión** | **Seguir, cambiar o parar** | **Luis juega con ella y ve las medidas** |
| 3. Para usar a diario | Lista de salas, chat, perfiles, ajustes, sonido, captcha y grabación | Luis puede jugar una semana sin abrir otro cliente |
| 4. Salas propias | Crear, administrar y cargar mapas | Una partida 4 contra 4 completa en una sala creada con la app |
| 5. Análisis | El analizador en Rust, mejorado, con resumen al acabar | Mismas cifras que el actual en los 67 replays |
| 6. Entrega | Instalador y retirada de la app de Electron | Funciona en un Windows limpio y en un PC modesto |

Cada paso tendrá su plan y se detiene para que Luis lo revise. El paso 5 necesita antes una conversación: qué esperaba Luis del análisis y no encontró.

Las pruebas automáticas de red usan salas propias y privadas. En salas ajenas solo entra Luis.

## Riesgos

| Riesgo | Qué se hace |
|---|---|
| La física no llega a ser idéntica | Se descubre en el paso 1, antes de invertir en lo demás |
| HaxBall cambia el protocolo o bloquea clientes no oficiales | No se puede evitar. El protocolo queda aislado en `red`; replays y análisis seguirían funcionando |
| Una sala expulsa a clientes no oficiales | Se respeta: no se añade nada para esquivar esa detección |
| Windows avisa de un programa sin firmar | Firmarlo cuesta dinero; se decide antes de publicar |

No se encontraron condiciones de uso publicadas en haxball.com que permitan o prohíban clientes de terceros. No es una autorización. Además, según la documentación de node-haxball, el servidor de conexión espera el origen `www.haxball.com`, así que un cliente que no sea la web tiene que declararlo; sin eso no se puede entrar a las salas oficiales. Luis debe aceptarlo al aprobar el diseño. Si el autor de HaxBall pone objeciones, se atienden.

## Licencias

- Nuestro código se escribe de nuevo. node-haxball (MIT) se usa como referencia del protocolo y árbitro en las pruebas; no va dentro del cliente.
- PandaRust y HaxAdCore (MIT) pueden consultarse. Si se copia algo, se conserva su aviso y se anota.
- No se usa código GPL (HaxBall Client, Haxfast) ni sin licencia.
- No se copian los gráficos ni los sonidos de HaxBall: serán propios o con licencia libre.
