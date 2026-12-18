# Compile OptiTech en Rust natif (un seul exécutable portable sans installation).
# Sortie : dist\OptiTech.exe
# -OutDir permet de compiler ailleurs si dist\OptiTech.exe est ouvert et verrouillé.
param([string]$OutDir)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    $fallback = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (Test-Path $fallback) { $cargo = $fallback }
    else { throw "cargo introuvable : installez la chaîne Rust depuis https://rustup.rs" }
} else {
    $cargo = $cargo.Source
}

$dist = if ($OutDir) { $OutDir } else { Join-Path $root 'dist' }
New-Item -ItemType Directory -Force -Path $dist | Out-Null

Push-Location $root
try {
    & $cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Compilation Rust échouée (code $LASTEXITCODE)." }
} finally {
    Pop-Location
}

$built = Join-Path $root 'target\release\OptiTech.exe'
if (-not (Test-Path $built)) { throw "Binaire introuvable après compilation : $built" }

$dest = Join-Path $dist 'OptiTech.exe'
Copy-Item -Force $built $dest

$f = Get-Item $dest
Write-Host ("OK : {0} ({1:N0} Ko / {2:N2} Mo)" -f $f.FullName, ($f.Length / 1KB), ($f.Length / 1MB))
