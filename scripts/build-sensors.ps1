# Builds the sensor reader of the Stats page into mods/sensors/payload, which
# src-tauri/build.rs puts inside Tabesh. Needs the .NET SDK. Run it before
# building Tabesh.
$ErrorActionPreference = 'Stop'
$sensors = Join-Path $PSScriptRoot '..\mods\sensors'

foreach ($folder in 'payload', 'bin', 'obj') {
    Remove-Item -Recurse -Force "$sensors\$folder" -ErrorAction SilentlyContinue
}
dotnet build "$sensors\TabeshSensors.csproj" -c Release -o "$sensors\payload"
if ($LASTEXITCODE) { throw 'The sensor reader did not build.' }
Get-ChildItem "$sensors\payload" -Recurse -Include *.pdb, *.xml | Remove-Item

# It must at least start and load its libraries. A CI machine has few sensors.
$report = & "$sensors\payload\TabeshSensors.exe" --once
if ($LASTEXITCODE) { throw 'The sensor reader did not run.' }
$report | Out-Host
if (-not ($report -match '^H\t')) { throw 'The sensor reader found no hardware.' }
