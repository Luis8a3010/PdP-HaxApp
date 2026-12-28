# Puente con DLSS 5

DLSS 5 solo habla con Direct3D 12 y Vulkan, y PdP HaxApp dibuja con OpenGL. `puente.cpp` comparte las imágenes entre los dos dentro de la tarjeta gráfica.

Es una opción en pruebas del estadio 3D. No va en el instalador ni en el programa, que funciona igual sin ella.

## Qué hace falta

- Una tarjeta RTX compatible con DLSS 5 y un controlador reciente.
- Visual Studio Build Tools con C++, para compilar.
- El kit de desarrollo de DLSS, de <https://github.com/NVIDIA/DLSS>: los archivos de `include` y `nvsdk_ngx_s.lib`, juntos en una carpeta.
- `nvngx_dlssnr.dll`, firmado por NVIDIA. No se puede repartir con este programa, así que no está aquí.

## Cómo se prepara

1. `compila.bat CARPETA_DEL_KIT CARPETA_DE_SALIDA` crea `puente.dll`.
2. `puente.dll` y `nvngx_dlssnr.dll` van en una carpeta `dlss5` junto a `pdp-haxapp.exe`.

En Ajustes, Gráficos, modo Experimental, se ve el estado. Si pone «No se pudo», el número es el que devuelve `puente.cpp` o, desde el 30, `app/src/arena/neural.rs`.
