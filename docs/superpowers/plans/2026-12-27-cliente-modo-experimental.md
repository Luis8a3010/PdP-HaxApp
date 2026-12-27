# Modo experimental y aviso de sincronía

**Objetivo:** un tercer modo gráfico con volumen, luz y cámara inclinable, que se personaliza solo en Ajustes → Gráficos. Antes, saber qué hacer cuando una partida deja de coincidir con la del anfitrión.

**Boceto:** `../bocetos/2026-12-27-graficos-y-menus.html`, pestaña Partida, Experimental.

## Reglas

- Cambia lo que se ve, nunca dónde está nadie. La base de cada disco está en su sitio exacto; solo sube su cara.
- El límite de vista del mapa se respeta también con la cámara inclinada: a lo lejos no puede verse más ancho que ese límite.
- Funciona con cualquier mapa: nada depende de las medidas del clásico. Un mapa con números imposibles no puede colgar el programa.
- Sin imágenes ajenas: el césped y los parches de la pelota se dibujan aquí.
- Los otros dos modos no cambian ni gastan más.

## Diseño

- **`look.rs`.** `Mode::Experimental` y `Look::depth: Option<Depth>`, con siete valores de 0 a 1: textura, luz, sombras, relieve, estela, redes e inclinación. `STYLES` trae "De día", "Noche con focos" y "Cámara 3D".
- **`field/depth.rs`.** `Stage` pasa del mapa a la pantalla con altura y perspectiva. `Effects` recuerda lo que se mueve: estela, giro de la pelota, patadas, red y papelillos.
- **Red.** Desde la línea de gol se busca hacia atrás el primer segmento que para a la pelota. Si no hay, no hay red.
- **Paredes.** Los segmentos visibles que chocan con algo se levantan un poco; las líneas pintadas quedan planas.
- **Ajustes.** Los siete controles y los tres estilos salen solo con este modo elegido, con vista previa.
- **Sincronía.** `Timeline` apunta los mensajes desde la última comprobación buena. Al separarse, la app lo guarda en `diagnostico.txt`, avisa y ofrece volver a entrar. Si no llegan datos durante más de un segundo, también se dice.

## Pasos

1. Sincronía: registro, botón y prueba de sala agitada.
2. Aspecto: valores, estilos, ida y vuelta y archivos dañados.
3. Dibujo: perspectiva, suelo, luz, discos, pelota, redes y efectos.
4. Ajustes y vista previa.
5. En pantalla, en el segundo monitor: varios mapas, inclinación, gol, pausa y ventana pequeña. FPS, retraso y memoria.


## Resultado

Hecho el 27 de diciembre de 2026, solo en local.

**Sincronía.** Una partida se separó en una sala pública y no se sabe por qué: no quedó registro. Lo que se miró en salas locales:

- La sala agitada (gente que entra y sale, discos, camisetas, patadas, pausas y mapas `.hbs` reales) no separa la partida. Tampoco entrar en ella en doce momentos distintos.
- Solo se separa si el anfitrión pone un avatar de más de dos letras, como un emoji de familia. Le pasa igual a un cliente de node-haxball, así que no es de este programa.
- Con cortes de red de 300 ms, la partida se queda quieta algo más de un segundo; con node-haxball, casi lo mismo.
- La extrapolación hace saltar más la pelota: con 93 ms de ping, 24 saltos por minuto sin ella y 45 con 175 ms.
- Un fallo propio al dibujar dejaba la ventana congelada. Ahora se apunta, se avisa y se cierra.

**Modo experimental.**

- Pruebas: 60 de la app, 17 del núcleo y 45 de la red, más 13 con salas locales. `clippy` sin avisos.
- En pantalla, en el segundo monitor: los tres estilos, gol, pausa, tiempo extra, camisetas, hockey, seis mapas `.hbs` reales, ventana de 640 por 420, el aviso de partida separada y volver a entrar.
- Medidas en este PC, con diez bots, 40 ms de retraso y 2 % de pérdida: unos 1.500 FPS sin límite, frente a 1.770 del clásico. Memoria: de 112 a 126 MB, frente a 101 a 120.
- De paso: las líneas de adorno de algunos mapas se levantaban como paredes, el suelo que no es verde llevaba franjas de césped, y con la cámara inclinada los nombres llenaban la memoria hasta 310 MB. Corregido.
- Sin probar: un PC modesto o con gráficos integrados.
