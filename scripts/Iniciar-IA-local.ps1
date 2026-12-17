param([string]$Pasta=(Join-Path $PSScriptRoot 'bench'))
$ErrorActionPreference='Stop'
$Pasta=(Resolve-Path -LiteralPath $Pasta).Path
$exe=Join-Path $Pasta 'runtime\ollama.exe'
if(!(Test-Path -LiteralPath $exe)){throw 'Selecione a pasta que contém runtime\ollama.exe e models ou use o Ollama instalado na porta 11434.'}
$env:OLLAMA_HOST='127.0.0.1:19473'
$env:OLLAMA_MODELS=Join-Path $Pasta 'models'
$env:OLLAMA_NO_CLOUD='1'
$env:OLLAMA_NUM_PARALLEL='1'
$env:OLLAMA_MAX_LOADED_MODELS='1'
$env:OLLAMA_CONTEXT_LENGTH='4096'
$env:OLLAMA_KEEP_ALIVE='6m'
& $exe serve
