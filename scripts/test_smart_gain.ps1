param(
    [string]$Audion = (Join-Path $PSScriptRoot '..\audion-rain.exe'),
    [string]$Output = (Join-Path $PSScriptRoot '..\QA-Smart-Gain')
)

$ErrorActionPreference = 'Stop'
$Audion = (Resolve-Path -LiteralPath $Audion).Path
$scorePath = Join-Path $PSScriptRoot '..\config\varredura-smart-gain.v6.json'
if (Test-Path -LiteralPath $Output) { throw "A pasta de saída já existe: $Output" }
$Output = (New-Item -ItemType Directory -Path $Output).FullName
$ffmpeg = (Get-Command ffmpeg.exe).Source

$cases = @(
    @{ Name = 'smart'; Enabled = $true }
    @{ Name = 'referencia'; Enabled = $false }
)
$result = [ordered]@{}
foreach ($case in $cases) {
    $score = Get-Content -LiteralPath $scorePath -Raw | ConvertFrom-Json
    $score.smart_gain = $case.Enabled
    $json = Join-Path $Output ($case.Name + '.json')
    $score | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $json -Encoding utf8
    $audio = Join-Path $Output ($case.Name + '.flac')
    $metadata = & $Audion render-procedural $json $audio
    if ($LASTEXITCODE) { throw "Falha ao renderizar $($case.Name)." }
    $result[$case.Name] = $metadata | ConvertFrom-Json
    $result[$case.Name].path = [IO.Path]::GetFileName($audio)

    Push-Location -LiteralPath $Output
    try {
        $log = $case.Name + '-loudness.txt'
        $filter = "ebur128=metadata=1:peak=true,ametadata=mode=print:file=$log"
        & $ffmpeg -hide_banner -loglevel error -i $audio -af $filter -f null NUL
        if ($LASTEXITCODE) { throw "Falha ao medir $($case.Name)." }
        $image = $case.Name + '-onda.png'
        & $ffmpeg -hide_banner -loglevel error -i $audio -filter_complex 'showwavespic=s=1000x130:colors=0x72a8ff' -frames:v 1 -update 1 $image
        if ($LASTEXITCODE) { throw "Falha ao desenhar a forma de onda de $($case.Name)." }
    } finally {
        Pop-Location
    }
}

$curves = @{}
foreach ($case in $cases) {
    $measurements = Get-Content -LiteralPath (Join-Path $Output ($case.Name + '-loudness.txt'))
    $values = [System.Collections.Generic.List[object]]::new()
    foreach ($line in $measurements) {
        if ($line -match 'pts_time:([0-9.]+)') {
            $time = [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture) + 0.1
        }
        if ($time -ge 3 -and $line -match '^lavfi\.r128\.S=(-?[0-9.]+)') {
            $lufs = [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture)
            $values.Add([pscustomobject]@{ Tempo = $time; Lufs = $lufs })
        }
    }
    if ($values.Count -eq 0) { throw "Sem medidas de loudness para $($case.Name)." }
    $curves[$case.Name] = $values
}

$combined = for ($index = 0; $index -lt $curves['smart'].Count; $index++) {
    [pscustomobject]@{
        tempo_seg = $curves['smart'][$index].Tempo
        smart_lufs = $curves['smart'][$index].Lufs
        referencia_lufs = $curves['referencia'][$index].Lufs
    }
}
$combined | Export-Csv -LiteralPath (Join-Path $Output 'loudness-curto-prazo.csv') -NoTypeInformation -Encoding utf8
$result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Output 'metricas.json') -Encoding utf8
if ($result.smart.true_peak_dbtp -gt -1.0) { throw "O pico verdadeiro excedeu -1.0 dBTP na varredura." }
$result | ConvertTo-Json -Depth 5
