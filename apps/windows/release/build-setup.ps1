[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Payload,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [ValidateSet('x86_64-pc-windows-msvc','x86_64-pc-windows-gnullvm')]
    [string] $Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'
$env:ATD_PAYLOAD = (Resolve-Path -LiteralPath $Payload).Path
& (Join-Path $env:ATD_PAYLOAD 'install.ps1') -Development -Action Verify
$source = Join-Path $PSScriptRoot '../installer/Cargo.toml'
[void][IO.Directory]::CreateDirectory($OutputDirectory)
$output = Join-Path $OutputDirectory 'install.exe'
$build = Join-Path ([IO.Path]::GetTempPath()) 'AtdWinSetupBuild'
$options = @()
if ($Target -eq 'x86_64-pc-windows-gnullvm') { $options += @('-C','linker=x86_64-w64-mingw32-clang') }
cargo rustc --release --locked --manifest-path $source --target $Target --target-dir $build -- @options --remap-path-prefix "$env:ATD_PAYLOAD=payload"
if ($LASTEXITCODE) { throw 'Setup build failed' }
Copy-Item -LiteralPath (Join-Path $build "$Target/release/install.exe") -Destination $output -Force
$hash = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$output.sha256","$hash  install.exe`n")
