param([switch]$SomentePacote,[string]$Ffmpeg='C:\ffmpeg')
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$versao=(Get-Content -Raw src-tauri/tauri.conf.json|ConvertFrom-Json).version
if($versao -ne (Get-Content -Raw ui/package.json|ConvertFrom-Json).version -or !(Select-String -Path Cargo.toml -SimpleMatch ('version = "'+$versao+'"'))){throw 'Versões divergentes'}
if(!$env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR=Join-Path $PSScriptRoot 'target'}
if(!$SomentePacote){
 npm.cmd --prefix ui ci
 if($LASTEXITCODE){throw 'npm ci'}
 npm.cmd --prefix ui run build
 if($LASTEXITCODE){throw 'Interface'}
 cargo build --release --workspace
 if($LASTEXITCODE){throw 'Compilação'}
}
$bin=Join-Path $env:CARGO_TARGET_DIR release
$dest='../2 - Programa portatil'
New-Item -ItemType Directory -Force "$dest/ffmpeg",'../1 - Instalador'|Out-Null
Copy-Item "$bin/audion-studio-ai.exe" "$dest/Bruma Studio.exe" -Force
Copy-Item "$bin/audion-studio-mcp.exe" "$dest/Bruma-MCP.exe" -Force
Copy-Item "$bin/audion-rain.exe" "$dest/Bruma-Chuva.exe" -Force
Copy-Item Leia-me.txt $dest -Force
Copy-Item "$Ffmpeg/bin/ffmpeg.exe","$Ffmpeg/LICENSE","$Ffmpeg/README.txt" "$dest/ffmpeg" -Force
$nsis="$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"
if(!(Test-Path $nsis)){$nsis='makensis.exe'}
& $nsis /V2 "/DVER=$versao" installer.nsi
if($LASTEXITCODE){throw 'Instalador'}
$files=@("$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/Leia-me.txt","$dest/ffmpeg")
Compress-Archive -LiteralPath $files -DestinationPath "../Bruma-Studio-v$versao-portatil.zip" -CompressionLevel Fastest -Force
Get-FileHash -LiteralPath @("../1 - Instalador/Bruma-Studio-v$versao-x64.exe","../Bruma-Studio-v$versao-portatil.zip","$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/ffmpeg/ffmpeg.exe")|ForEach-Object {$_.Hash+'  '+(Split-Path $_.Path -Leaf)}|Set-Content ../SHA256.txt

