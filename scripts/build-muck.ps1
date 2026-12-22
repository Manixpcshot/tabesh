# Builds the Muck plugin and gathers what Tabesh adds to the game into
# mods/muck/payload, which src-tauri/build.rs puts inside Tabesh. Needs the
# .NET SDK. Run it before building Tabesh.
$ErrorActionPreference = 'Stop'
$muck = Join-Path $PSScriptRoot '..\mods\muck'

# BepInEx (LGPL-2.1, https://github.com/BepInEx/BepInEx), pinned by hash.
$version = '5.4.23.6'
$hash = '6c57a714a892efb4e9e1fef63d608a3391f30ec984031c465404e4ee381a0755'
$zip = Join-Path $env:TEMP "BepInEx_$version.zip"
Invoke-WebRequest "https://github.com/BepInEx/BepInEx/releases/download/v$version/BepInEx_win_x64_$version.zip" -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $hash) { throw 'BepInEx does not match its hash.' }
foreach ($folder in 'bepinex', 'payload', 'out') {
    Remove-Item -Recurse -Force "$muck\$folder" -ErrorAction SilentlyContinue
}
Expand-Archive $zip "$muck\bepinex"

dotnet run --project "$muck\test\Test.csproj"
if ($LASTEXITCODE) { throw 'The Muck cheat tests failed.' }
dotnet build "$muck\TabeshCheats.csproj" -c Release -o "$muck\out"
if ($LASTEXITCODE) { throw 'The Muck plugin did not build.' }

$plugin = New-Item -ItemType Directory -Force "$muck\payload\BepInEx\plugins\TabeshCheats"
Copy-Item "$muck\out\TabeshCheats.dll" $plugin
Copy-Item -Recurse "$muck\bepinex\BepInEx\core" "$muck\payload\BepInEx\core"
foreach ($file in 'winhttp.dll', 'doorstop_config.ini', '.doorstop_version') {
    Copy-Item "$muck\bepinex\$file" "$muck\payload"
}
