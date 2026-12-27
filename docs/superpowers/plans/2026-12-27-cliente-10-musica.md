# Cliente, paso 10: música

**Objetivo:** ver y manejar desde el cliente lo que suena en Spotify, el navegador u otro programa, y poner canciones propias, sin perder imágenes por segundo.

**Spec:** `docs/superpowers/specs/2026-12-27-cliente-app-completa-design.md`, «Música». Bocetos: «Bocetos del cliente de HaxBall», página «En la partida». Luis eligió **solo aviso** en la partida y que la música **baje en los goles**. No se sube nada.

## Reglas

- Se maneja lo que ya suena con los controles multimedia de Windows. Sin cuentas, sin claves y sin conectarse a Spotify.
- El volumen de otro programa solo se toca en dos casos: al mover su barra y en los goles. En los goles solo baja el que suena, y siempre vuelve: también al cerrar en mitad de un gol o si el programa se cierra mal. Si alguien lo cambia a mano mientras tanto, manda lo suyo.
- Títulos, portadas y archivos no son de fiar: con tope de tamaño, y uno que no se pueda leer se salta.
- Todo lo de Windows y los archivos va en otro hilo: la partida no espera nunca por la música.

## Tareas

1. **Volumen en los goles** (`app/src/music/duck.rs`). Pruebas con programas de mentira: baja y vuelve, dos goles seguidos, cambio a mano, cierre a mitad, cierre malo, programa que se cierra estando bajo.
2. **Lo que suena en Windows** (`app/src/music/programs.rs`): título, artista, portada, tiempo y órdenes.
3. **Carpeta propia** (`app/src/music/deck.rs`): MP3, OGG, FLAC y WAV. Pruebas: lee y convierte un WAV, y uno roto se salta.
4. **Quién manda** (`app/src/music.rs`): suena lo último que se puso, nunca dos cosas a la vez.
5. **Pantalla Música** en los dos menús, aviso y mandos en la partida, y teclas F5, F6 y F7.
6. **Prueba en ventana y medidas** contra el paso 9.

## Review Focus

- Reproductor que cambia el título antes que la portada, o que no da duración.
- Ventana estrecha: el aviso no tapa el chat ni la sala.
- Quien ya usara F5, F6 o F7 para otra cosa la conserva.
- Quitar los auriculares con una canción de la carpeta sonando.
- Dos ventanas del cliente abiertas a la vez.

## Resultado

- **Pantalla Música** en los dos menús, aviso al lado del chat, mandos con Esc y teclas F5, F6 y F7. En ventanas estrechas los mandos van dentro de la sala.
- **Probado con un Edge aparte** y canciones casi mudas: título, artista, portada, tiempo, pausa, siguiente, volumen, y paso a la carpeta propia pausando Edge. La copia de prueba solo podía manejar ese Edge, porque Luis tenía Stremio sonando.
- **Goles, medido desde fuera:** Edge baja del 100 al 30 % en 0,3 segundos, espera unos 3,3 y vuelve al 100 en 1 segundo. Cerrando el programa a la fuerza con el volumen bajado, al abrirlo otra vez lo devolvió. Los demás programas no se movieron.
- **Fallo encontrado probando:** si lo único que había estaba en pausa y Windows no lo daba como actual, no salía. Ahora se enseña.
- **Archivos rotos:** uno que hacía fallar al lector de WAV se salta sin cerrar el programa.
- **Contra el paso 9**, con 11 jugadores, 40 ms y 2 % de pérdida: 119 FPS y unos 12,6 ms de tecla a imagen en las dos. En partida, 121 MB frente a 111, y el mismo procesador. Menú quieto: 0,3 % de un núcleo y 110 MB. El programa pasa de 16,8 a 18,8 MB.

Pendiente:

- Probarlo con Spotify, Stremio y el navegador de Luis, y con canciones de verdad en MP3, OGG y FLAC: en ventana solo se usaron WAV.
- Quitar los auriculares con una canción de la carpeta sonando, y dos ventanas del cliente a la vez.
- `media_hora` y las dos pruebas de sala agitada no se repitieron: piden una duración o una carpeta de mapas. Este paso no toca la conexión ni la simulación.
