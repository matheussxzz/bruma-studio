param([switch]$SomentePacote,[string]$Ffmpeg='C:\ffmpeg')
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$versao=(Get-Content -Raw src-tauri/tauri.conf.json|ConvertFrom-Json).version
if($versao -ne (Get-Content -Raw ui/package.json|ConvertFrom-Json).version -or !(Select-String -Path Cargo.toml -SimpleMatch ('version = "'+$versao+'"'))){throw 'Versões divergentes'}
if(!$env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR=Join-Path $PSScriptRoot 'target'}
# Node lê o lockfile: o ConvertFrom-Json do PowerShell 5.1 recusa a chave vazia dele.
node -e "const l=require('./ui/package-lock.json'),v=process.argv[1];process.exit(l.version===v&&l.packages[''].version===v?0:1)" $versao
if($LASTEXITCODE){throw 'Lockfile npm divergente'}
if(!$SomentePacote){
 npm.cmd --prefix ui ci
 if($LASTEXITCODE){throw 'npm ci'}
 npm.cmd --prefix ui run build
 if($LASTEXITCODE){throw 'Interface'}
 # O executável é público: sem isto, ele guarda a pasta pessoal de quem compilou.
 $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"+[char]31+"--remap-path-prefix=$PSScriptRoot=bruma"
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
# Quem integra lê este arquivo para saber se o programa instalado aceita o modo agente, sem executá-lo.
$protocolo=[int][regex]::Match((Get-Content -Raw src-tauri/src/agente.rs),'const PROTOCOLO: u32 = (\d+);').Groups[1].Value
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "$dest/bruma-agente.json"),(@{protocolo=$protocolo;versao=$versao;exe='Bruma Studio.exe';argumento='--agente';acoes=@('estado','criar','variar','ajustar','abrir','canal','exportar','acompanhar')}|ConvertTo-Json))
Copy-Item $ffexe,"$Ffmpeg/LICENSE","$Ffmpeg/README.txt" "$dest/ffmpeg" -Force
$nsis=Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS*\makensis.exe" -ErrorAction SilentlyContinue|Select-Object -Last 1 -ExpandProperty FullName
if(!$nsis){$nsis='makensis.exe'}
& $nsis /V2 "/DVER=$versao" installer.nsi
if($LASTEXITCODE){throw 'Instalador'}
$files=@("$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/Bruma Encoder.exe","$dest/Leia-me.txt","$dest/bruma-agente.json","$dest/ffmpeg")
$extras=Get-ChildItem -LiteralPath "$dest/ffmpeg" -Force | Where-Object Name -NotIn @('ffmpeg.exe','LICENSE','README.txt')
if($extras){throw 'Há arquivos extras em out/2 - Programa portatil/ffmpeg. Use uma pasta de saída limpa.'}
Compress-Archive -LiteralPath $files -DestinationPath "out/Bruma-Studio-v$versao-portatil.zip" -CompressionLevel Fastest -Force
Get-FileHash -LiteralPath @("out/1 - Instalador/Bruma-Studio-v$versao-x64.exe","out/Bruma-Studio-v$versao-portatil.zip","$dest/Bruma Studio.exe","$dest/Bruma-MCP.exe","$dest/Bruma-Chuva.exe","$dest/Bruma Encoder.exe","$dest/ffmpeg/ffmpeg.exe")|ForEach-Object {$_.Hash+'  '+(Split-Path $_.Path -Leaf)}|Set-Content out/SHA256.txt
