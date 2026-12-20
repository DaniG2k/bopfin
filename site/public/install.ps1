# Bopfin for Windows. Build the embedded UI first, then install the Rust binary.
# Requires Git, Bun, Rust 1.90+ and the Visual Studio C++ build tools.
$ErrorActionPreference = 'Stop'

foreach ($tool in 'git', 'bun', 'cargo') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "Install $tool and reopen PowerShell before running the Bopfin installer."
    }
}

$workspace = Join-Path ([System.IO.Path]::GetTempPath()) ("bopfin-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $workspace -ErrorAction Stop | Out-Null
Push-Location -LiteralPath $workspace
try {
    git clone --depth 1 https://github.com/DaniG2k/bopfin.git .
    if ($LASTEXITCODE -ne 0) { throw 'Could not download Bopfin.' }

    Set-Location web
    bun install --frozen-lockfile
    if ($LASTEXITCODE -ne 0) { throw 'Could not install web dependencies.' }
    bun run build
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the web interface.' }

    Set-Location ..
    cargo install --locked --path server --bin bopfin
    if ($LASTEXITCODE -ne 0) { throw 'Could not install Bopfin.' }
    Write-Host 'Installed. Run bopfin.exe serve to start Bopfin.'
}
finally {
    Pop-Location
    try {
        if (Test-Path -LiteralPath $workspace) {
            Remove-Item -LiteralPath $workspace -Recurse -Force
        }
    }
    catch {
        Write-Warning $_
    }
}
