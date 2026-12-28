@echo off
rem compila.bat CARPETA_DEL_KIT_DE_NVIDIA CARPETA_DE_SALIDA
for /f "usebackq delims=" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -products * -latest -property installationPath`) do set VS=%%i
if not defined VS set VS=%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul 2>nul
cl /nologo /std:c++17 /EHsc /O2 /MT /W3 /LD /I "%~1\include" "%~dp0puente.cpp" /Fo"%~2\puente.obj" /link "%~1\nvsdk_ngx_s.lib" d3d12.lib dxgi.lib user32.lib advapi32.lib shell32.lib /implib:"%~2\puente.lib" /out:"%~2\puente.dll"
if errorlevel 1 exit /b 1
del "%~2\puente.obj" "%~2\puente.lib" "%~2\puente.exp"
