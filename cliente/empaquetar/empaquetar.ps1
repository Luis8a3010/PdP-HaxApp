# Compila PdP HaxApp y deja en `cliente\salida` el instalador, el ZIP portable y sus sumas SHA-256.
#   powershell -ExecutionPolicy Bypass -File cliente\empaquetar\empaquetar.ps1 [-Nsis RUTA\makensis.exe]
param([string]$Nsis)
$ErrorActionPreference = 'Stop'
$client = Split-Path $PSScriptRoot
$name = 'PdP HaxApp'
$version = [regex]::Match([IO.File]::ReadAllText("$client\Cargo.toml"), '(?m)^version = "([\d.]+)"').Groups[1].Value
$out = "$client\salida"
$portable = "$out\$name"

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE) { throw "$Program terminó con el código $LASTEXITCODE" }
}

if (-not $Nsis) {
    $known = @((Get-Command makensis -ErrorAction SilentlyContinue).Source, "${env:ProgramFiles(x86)}\NSIS\makensis.exe")
    $Nsis = $known | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $Nsis) { throw 'Hace falta NSIS 3 (https://nsis.sourceforge.io) o decir dónde está con -Nsis' }
}

# Sin las rutas de este PC dentro, y sin pedir las bibliotecas de Visual C++ a quien lo use.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$client=cliente",
    '-Ctarget-feature=+crt-static', '-Ccontrol-flow-guard=yes', '-Clink-arg=/PDBALTPATH:%_PDB%', '-Clink-arg=/Brepro'
) -join [char]0x1f
# Lo mismo para las partes escritas en C. Unas usan el nombre corto de la carpeta (CARGO~1): se quita desde la de encima.
$env:CFLAGS = "/d1trimfile:$(Split-Path $cargo)\"
Push-Location $client
try {
    Invoke-Checked cargo @('build', '--release', '--locked', '--bin', 'pdp-haxapp', '--target-dir', 'target\final')
    # Solo lo de la vez anterior: en la carpeta puede haber más cosas.
    foreach ($old in $portable, "$out\PdP-HaxApp-*.zip", "$out\PdP-HaxApp-*.exe", "$out\SHA256SUMS.txt") {
        if (Test-Path $old) { Remove-Item $old -Recurse -Force }
    }
    New-Item -ItemType Directory -Force $portable | Out-Null
    Copy-Item 'target\final\release\pdp-haxapp.exe' "$portable\$name.exe"
    Copy-Item 'empaquetar\README.txt' $portable
    Invoke-Checked node @('empaquetar\licencias.mjs', "$portable\LICENSES.txt")
    Compress-Archive $portable "$out\PdP-HaxApp-$version-portable.zip"
    $setup = "$out\PdP-HaxApp-$version-setup.exe"
    Invoke-Checked $Nsis @('/V2', '/INPUTCHARSET', 'UTF8', "/DVERSION=$version", "/DORIGEN=$portable", "/DSALIDA=$setup", 'empaquetar\instalador.nsi')
    $sums = Get-ChildItem "$out\PdP-HaxApp-$version-*" -File | Sort-Object Name | ForEach-Object {
        '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
    }
    [IO.File]::WriteAllText("$out\SHA256SUMS.txt", ($sums -join "`n") + "`n")
    Get-ChildItem "$out\PdP-HaxApp-$version-*" -File | Format-Table Name, Length
    $sums
} finally {
    Pop-Location
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS, Env:CFLAGS
}
