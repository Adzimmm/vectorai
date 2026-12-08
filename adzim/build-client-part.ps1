#Requires -Version 7
<#
.SYNOPSIS
  Stage "VectorAI (Client)" (Claude only, for AiClient) into an AiClient folder on Windows.

.DESCRIPTION
  Called by filmcraft-adzim's adzim\build-client.ps1, which builds PremiereAI (Client), downloads the tools and makes
  the installer:
    & vektorkraf-adzim\adzim\build-client-part.ps1 -Stage <AiClient dir> -Version 1.0 -Tools <dir> -UpdateUrl <url>

  Builds (unless -SkipBuild) vectorcraft.exe, vectorcraft-cli.exe and the launcher for x86_64-pc-windows-msvc, then
  makes <Stage>\VectorAI (Client)\:
    VectorAI (Client).exe   the launcher (adzim\launcher): data in %APPDATA%\VectorAI (Client), control port 7996
    vectorcraft.exe         the engine (VectorAI's window, with the Adzim panel)
    adzim\                  kraf_otak.py (the brain), VEKTORKRAF.md (its guide), vectorcraft-cli.exe (its MCP server),
                            build.json (client, app_name, port, engine, version, update_url),
                            app-icon.png and app.ico (the icon with its red CLIENT ribbon)
    tools\                  uv.exe, ffmpeg.exe … copied from -Tools (not codex.exe: Claude only; Claude Code comes with
                            the panel's first sign-in, from Anthropic's own installer)
    LICENSE-MIT, LICENSE-APACHE, NOTICE, licenses\

.EXAMPLE
  pwsh adzim\build-client-part.ps1 -Stage dist\aiclient\AiClient -Version 1.0 -Tools dist\aiclient\cache\tools `
    -UpdateUrl https://raw.githubusercontent.com/Adzimmm/aiclient-releases/main/latest.json
#>
param(
  [Parameter(Mandatory)] [string] $Stage,
  [Parameter(Mandatory)] [string] $Version,
  [Parameter(Mandatory)] [string] $Tools,
  [Parameter(Mandatory)] [string] $UpdateUrl,
  [switch] $SkipBuild
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Name = 'VectorAI (Client)'
$Port = 7996
$Engine = 'vectorcraft.exe'
$Target = 'x86_64-pc-windows-msvc'
$App = Join-Path $Stage $Name

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# ---- build
if (-not $SkipBuild) {
  Push-Location $Root
  try {
    Invoke-Native 'rustup target' { rustup target add $Target }
    # Static CRT: clients need no VC++ redistributable (as packaging\windows\package.ps1 does), for this target only
    $flagVar = 'CARGO_TARGET_' + ($Target.ToUpper() -replace '-', '_') + '_RUSTFLAGS'
    $oldFlags = [Environment]::GetEnvironmentVariable($flagVar)
    [Environment]::SetEnvironmentVariable($flagVar, '-C target-feature=+crt-static')
    $env:VECTORCRAFT_BUILD_CHANNEL = 'stable'
    try {
      Invoke-Native 'cargo build (VectorAI)' { cargo build --release --locked -p vectorcraft -p vectorcraft-cli --target $Target }
      Invoke-Native 'cargo build (VectorAI launcher)' { cargo build --release --manifest-path adzim\launcher\Cargo.toml --target $Target }
    } finally { [Environment]::SetEnvironmentVariable($flagVar, $oldFlags) }
  } finally { Pop-Location }
}
$Bin = Join-Path $Root "target\$Target\release"
$Launcher = Join-Path $Root "adzim\launcher\target\$Target\release\aiclient-launcher.exe"
foreach ($f in @((Join-Path $Bin $Engine), (Join-Path $Bin 'vectorcraft-cli.exe'), $Launcher)) {
  if (-not (Test-Path -LiteralPath $f)) { throw "missing $f (build first, without -SkipBuild)" }
}
foreach ($t in @('uv.exe')) {
  if (-not (Test-Path -LiteralPath (Join-Path $Tools $t))) { throw "missing $t in $Tools" }
}

# ---- stage
if (Test-Path -LiteralPath $App) { Remove-Item -LiteralPath $App -Recurse -Force }
$Adz = Join-Path $App 'adzim'
New-Item -ItemType Directory -Force -Path $Adz, (Join-Path $App 'tools') | Out-Null
Copy-Item -LiteralPath $Launcher -Destination (Join-Path $App "$Name.exe")
Copy-Item -LiteralPath (Join-Path $Bin $Engine) -Destination $App
Copy-Item -LiteralPath (Join-Path $Bin 'vectorcraft-cli.exe') -Destination $Adz
Copy-Item -Path (Join-Path $Tools '*') -Destination (Join-Path $App 'tools') -Recurse -Exclude 'codex*'
foreach ($f in 'kraf_otak.py', 'VEKTORKRAF.md') { Copy-Item -LiteralPath (Join-Path $Root "adzim\$f") -Destination $Adz }
# its own icon, with a red CLIENT ribbon: the window and taskbar (app-icon.png, read by the engine) and the Start menu
# shortcut (app.ico, used by build-client.ps1's installer)
Copy-Item -LiteralPath (Join-Path $Root 'adzim\brand\vectorai-client-256.png') -Destination (Join-Path $Adz 'app-icon.png')
Copy-Item -LiteralPath (Join-Path $Root 'adzim\brand\vectorai-client.ico') -Destination (Join-Path $Adz 'app.ico')
foreach ($f in 'NOTICE', 'LICENSE-MIT', 'LICENSE-APACHE') { Copy-Item -LiteralPath (Join-Path $Root $f) -Destination $App }
if (Test-Path -LiteralPath (Join-Path $Root 'licenses')) { Copy-Item -LiteralPath (Join-Path $Root 'licenses') -Destination $App -Recurse }

Push-Location $Root
try { $commit = (git rev-parse HEAD).Trim() } finally { Pop-Location }
# version and pai_version are both the AiClient version: the panel compares it with latest.json's
$b = [ordered]@{
  version = $Version; pai_version = $Version; commit = $commit; branch = 'adzim'; repo = ''
  built = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  client = $true; app_name = $Name; update_url = $UpdateUrl; port = $Port; engine = $Engine
}
[IO.File]::WriteAllText((Join-Path $Adz 'build.json'), ($b | ConvertTo-Json -Compress), [Text.UTF8Encoding]::new($false))
Write-Output "Staged $App ($Version)"
