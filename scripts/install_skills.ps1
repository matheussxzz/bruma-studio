# Instalador das 12 Skills Recomendadas — Audion Studio AI
# Executa npx.cmd (contorna bloqueio de ExecutionPolicy do npx.ps1 no Windows)

$ErrorActionPreference = "Continue"

$skills = @(
  "nodnarbnitram/claude-code-extensions@tauri-v2",
  "apollographql/skills@rust-best-practices",
  "wshobson/agents@rust-async-patterns",
  "vercel-labs/agent-skills@vercel-react-best-practices",
  "martinholovsky/claude-skills-generator@SQLite Database Expert",
  "github/awesome-copilot@rust-mcp-server-generator",
  "anthropics/claude-plugins-official@build-mcp-server",
  "anthropics/skills@frontend-design",
  "emilkowalski/skills@apple-design",
  "riekelt/multi-agent-review@multi-agent-review",
  "gamedev-skills/awesome-gamedev-agent-skills@audio-design",
  "digitalsamba/claude-code-video-toolkit@ffmpeg"
)

Write-Host "===============================================" -ForegroundColor Cyan
Write-Host " Instalando/Atualizando 12 Skills (Escopo -g)  " -ForegroundColor Cyan
Write-Host "===============================================" -ForegroundColor Cyan

foreach ($s in $skills) {
  Write-Host "`n-> $s" -ForegroundColor Yellow
  & npx.cmd --yes skills add $s -g -y
}

Write-Host "`nConcluido! Verifique em: $env:USERPROFILE\.gemini\config\skills" -ForegroundColor Green
