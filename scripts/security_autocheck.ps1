<#
.SYNOPSIS
  Auto-Check de Seguranca, Toolchain e Integridade — Audion Studio AI v1.0.0
.DESCRIPTION
  Verifica dependencias do PC, skills instaladas, integridade do schema da EDL e
  isolamento de pastas (Cofre VFX opcional em modo Read-Only vs Workspace/Exports).
#>

param(
  [string]$VfxVaultPath = "D:\Meu Drive\MEU NEGÓCIO\CANAIS\EDIÇÃO\SFX\pond5"
)

$env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User")
$ErrorActionPreference = "SilentlyContinue"
$ProjectRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Failures = 0
$Warnings = 0

function Check-Pass($msg) { Write-Host "[PASS] $msg" -ForegroundColor Green }
function Check-Warn($msg) { Write-Host "[WARN] $msg" -ForegroundColor Yellow; $script:Warnings++ }
function Check-Fail($msg) { Write-Host "[FAIL] $msg" -ForegroundColor Red; $script:Failures++ }

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host " Audion Studio AI v1.0.0 — Auto-Check de Seguranca & Setup  " -ForegroundColor Cyan
Write-Host "============================================================`n" -ForegroundColor Cyan

# 1. Toolchain para compilar e rodar
Write-Host "--- 1. Toolchain de Desenvolvimento ---" -ForegroundColor White
$tools = @(
  @{ Name="Node.js"; Cmd="node"; Req=$true },
  @{ Name="npm"; Cmd="npm"; Req=$true },
  @{ Name="Rust (rustc)"; Cmd="rustc"; Req=$true },
  @{ Name="Cargo"; Cmd="cargo"; Req=$true },
  @{ Name="FFmpeg (320kbps MP3)"; Cmd="ffmpeg"; Req=$true },
  @{ Name="Claude Code CLI"; Cmd="claude"; Req=$false }
)
foreach ($t in $tools) {
  $found = Get-Command $t.Cmd -ErrorAction SilentlyContinue
  if ($found) {
    Check-Pass "$($t.Name): $($found.Source)"
  } elseif ($t.Req) {
    Check-Fail "$($t.Name) nao encontrado no PATH."
  } else {
    Check-Warn "$($t.Name) nao encontrado no PATH (opcional se usar apenas Antigravity)."
  }
}

# 2. Skills instaladas no Antigravity
Write-Host "`n--- 2. Skills Essenciais Instaladas ---" -ForegroundColor White
$skillsDir = Join-Path $env:USERPROFILE ".gemini\config\skills"
$expectedSkills = @(
  "tauri-v2", "rust-best-practices", "rust-async-patterns",
  "vercel-react-best-practices", "sqlite-database-expert",
  "rust-mcp-server-generator", "build-mcp-server",
  "frontend-design", "apple-design", "multi-agent-review",
  "audio-design", "ffmpeg"
)
foreach ($sk in $expectedSkills) {
  $p = Join-Path $skillsDir $sk
  if (Test-Path $p) {
    Check-Pass "Skill '$sk' presente"
  } else {
    # Tenta busca case-insensitive por nome parecido
    $alt = Get-ChildItem $skillsDir -Directory | Where-Object { $_.Name -like "*$($sk -replace 'sqlite-database-expert','SQLite*')*" }
    if ($alt) {
      Check-Pass "Skill '$($alt.Name)' presente"
    } else {
      Check-Fail "Skill '$sk' ausente em $skillsDir (rode scripts\install_skills.ps1)"
    }
  }
}

# 3. Integridade da Estrutura do Projeto e Contratos de Seguranca
Write-Host "`n--- 3. Estrutura, Schemas & Templates MCP ---" -ForegroundColor White
$requiredFiles = @(
  "config\edl.schema.json",
  "config\mcp_antigravity_template.json",
  "config\mcp_claude_code_template.json",
  "prompts\00_PROMPT_MESTRE_CRIACAO_V1.md",
  "prompts\01_SISTEMA_EQUIPE_SOUND_DESIGN.md",
  "docs\00_ARQUITETURA_GERAL.md"
)
foreach ($rf in $requiredFiles) {
  $fp = Join-Path $ProjectRoot $rf
  if (Test-Path $fp) { Check-Pass "Arquivo OK: $rf" } else { Check-Fail "Arquivo ausente: $rf" }
}

# Valida JSONs
foreach ($jf in @("config\edl.schema.json", "config\mcp_antigravity_template.json", "config\mcp_claude_code_template.json")) {
  $fp = Join-Path $ProjectRoot $jf
  if (Test-Path $fp) {
    try {
      $null = Get-Content $fp -Raw | ConvertFrom-Json
      Check-Pass "JSON valido: $jf"
    } catch {
      Check-Fail "JSON invalido: $jf -> $($_.Exception.Message)"
    }
  }
}

# Verifica politica Zero-Shell nos templates MCP
$claudeTpl = Join-Path $ProjectRoot "config\mcp_claude_code_template.json"
if (Test-Path $claudeTpl) {
  $raw = Get-Content $claudeTpl -Raw
  if ($raw -match '"Bash,Write,Edit' -and $raw -match '"AUDION_ALLOW_SHELL":\s*"false"') {
    Check-Pass "Politica Zero-Shell confirmada em mcp_claude_code_template.json"
  } else {
    Check-Fail "Politica Zero-Shell ausente ou alterada em mcp_claude_code_template.json"
  }
}

# 4. Espaco em Disco para Renders de 10h (WAV RF64 + MP3 320 kbps + margem 5 GB)
Write-Host "`n--- 4. Guarda de Espaco em Disco (Projeto 10h) ---" -ForegroundColor White
$driveLetter = (Split-Path -Qualifier $ProjectRoot).TrimEnd(':')
$drive = Get-PSDrive -Name $driveLetter
if ($drive) {
  $freeGB = [math]::Round($drive.Free / 1GB, 2)
  if ($freeGB -ge 17) {
    Check-Pass "Disco $driveLetter`: com $freeGB GB livres (suficiente para WAV 24b/48k + MP3 320k + 5 GB margem)"
  } else {
    Check-Warn "Disco $driveLetter`: com apenas $freeGB GB livres (recomendado >= 17 GB livres no volume de Exports/)"
  }
}

# 5. Validacao Opcional da Pasta do Cofre VFX (Isolamento de Zonas)
if ($VfxVaultPath -ne "") {
  Write-Host "`n--- 5. Isolamento do Cofre VFX (Zona A Read-Only) ---" -ForegroundColor White
  if (Test-Path $VfxVaultPath) {
    $resolvedVault = (Resolve-Path $VfxVaultPath).Path.TrimEnd('\')
    $resolvedProj = (Resolve-Path $ProjectRoot).Path.TrimEnd('\')
    if ($resolvedProj.StartsWith($resolvedVault, [System.StringComparison]::OrdinalIgnoreCase) -or
        $resolvedVault.StartsWith($resolvedProj, [System.StringComparison]::OrdinalIgnoreCase)) {
      Check-Fail "PERIGO: Cofre VFX e Workspace do Projeto nao podem estar um dentro do outro!"
    } else {
      Check-Pass "Cofre VFX isolado do Workspace: $resolvedVault"
    }
  } else {
    Check-Fail "Caminho informado de Cofre VFX nao existe: $VfxVaultPath"
  }
}

# 6. Binarios Compilados & Registro MCP Antigravity
Write-Host "`n--- 6. Binarios v1.0.0 & Conexao Antigravity MCP ---" -ForegroundColor White
foreach ($bin in @("target\release\audion-studio-ai.exe", "target\release\audion-studio-mcp.exe", "ui\dist\index.html")) {
  $bp = Join-Path $ProjectRoot $bin
  if (Test-Path $bp) { Check-Pass "Build OK: $bin" } else { Check-Fail "Build ausente: $bin" }
}
$agyMcp = Join-Path $env:USERPROFILE ".gemini\antigravity\mcp_config.json"
if (Test-Path $agyMcp) {
  $mcpJson = Get-Content $agyMcp -Raw -Encoding UTF8 | ConvertFrom-Json
  if ($mcpJson.mcpServers.'audion-studio') {
    Check-Pass "MCP 'audion-studio' registrado em mcp_config.json (Antigravity)"
  } else {
    Check-Fail "MCP 'audion-studio' ausente em mcp_config.json"
  }
} else {
  Check-Warn "Arquivo mcp_config.json do Antigravity nao encontrado"
}

Write-Host "`n============================================================" -ForegroundColor Cyan
Write-Host " Resultado: $Failures falha(s) | $Warnings aviso(s)" -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan
if ($Failures -gt 0) { exit 1 } else { exit 0 }
