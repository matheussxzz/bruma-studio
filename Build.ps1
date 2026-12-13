param([switch]$SomentePacote,[string]$Ffmpeg='C:\ffmpeg')
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$versao=(Get-Content -Raw src-tauri/tauri.conf.json|ConvertFrom-Json).version
if($versao -ne (Get-Content -Raw ui/package.json|ConvertFrom-Json).version -or !(Select-String -Path Cargo.toml -SimpleMatch ('version = "'+$versao+'"'))){throw 'Versões divergentes'}
if(!$env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR=Join-Path $PSScriptRoot 'target'}
$lock=Get-Content -Raw ui/package-lock.json|ConvertFrom-Json -AsHashtable
if($lock.version -ne $versao -or $lock.packages[''].version -ne $versao){throw 'Lockfile npm divergente'}
if(!$SomentePacote){
 npm.cmd --prefix ui ci
 if($LASTEXITCODE){throw 'npm ci'}
 npm.cmd --prefix ui run build
 if($LASTEXITCODE){throw 'Interface'}
 cargo build --release --workspace --locked
 if($LASTEXITCODE){throw 'Compilação'}
}
$ffexe=Join-Path $Ffmpeg 'bin/ffmpeg.exe'
if(!(Test-Path -LiteralPath $ffexe)){$ffexe=Join-Path $Ffmpeg 'ffmpeg.exe'}
foreach($item in @($ffexe,"$Ffmpeg/LICENSE","$Ffmpeg/README.txt")){
 if(!(Test-Path -LiteralPath $item -PathType Leaf)){throw "Arquivo ausente: $item"}
}
$bin=Join-Path $env:CARGO_TARGET_DIR release
$dest='out/2 - Programa portatil'
New-Item -ItemType Directory -Force "$dest/ffmpeg",'out/1 - Instalador'|Out-Null
Copy-Item "$bin/audion-studio-ai.exe" "$dest/Bruma Studio.exe" -Force
Copy-Item "$bin/audion-studio-mcp.exe" "$dest/Bruma-MCP.exe" -Force
Copy-Item "$bin/audion-studio-ai.exe" "$dest/Bruma Encoder.exe" -Force
Copy-Item "$bin/audion-rain.exe" "$dest/Bruma-Chuva.exe" -Force
Copy-Item Leia-me.txt $dest -Force
Copy-Item $ffexe,"$Ffmpeg/LICENSE","$Ffmpeg/README.txt" "$dest/ffmpeg" -Force
$nsis="$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"
if(!(Test-Path $nsis)){$nsis='makensis.exe'}
& $nsis /V2 "/DVER=$versao" installer.nsi
if($LASTEXITCODE){throw 'Instalador'}
$files=@("$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/Bruma Encoder.exe","$dest/Leia-me.txt","$dest/ffmpeg")
$extras=Get-ChildItem -LiteralPath "$dest/ffmpeg" -Force | Where-Object Name -NotIn @('ffmpeg.exe','LICENSE','README.txt')
if($extras){throw 'Há arquivos extras em out/2 - Programa portatil/ffmpeg. Use uma pasta de saída limpa.'}
Compress-Archive -LiteralPath $files -DestinationPath "out/Bruma-Studio-v$versao-portatil.zip" -CompressionLevel Fastest -Force
Get-FileHash -LiteralPath @("out/1 - Instalador/Bruma-Studio-v$versao-x64.exe","out/Bruma-Studio-v$versao-portatil.zip","$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/Bruma Encoder.exe","$dest/ffmpeg/ffmpeg.exe")|ForEach-Object {$_.Hash+'  '+(Split-Path $_.Path -Leaf)}|Set-Content out/SHA256.txt
