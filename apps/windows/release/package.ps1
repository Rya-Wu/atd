#requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Signed')]
param(
    [Parameter(Mandatory)] [string] $BinaryDirectory,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [string] $ThirdPartyNotices,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')] [string] $Version,
    [Parameter(Mandatory,ParameterSetName='Signed')] [ValidatePattern('^[0-9a-fA-F]{40}$')] [string] $CertificateThumbprint,
    [Parameter(Mandatory,ParameterSetName='Development')] [switch] $Development
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($Development) {
    $channel = 'development'
} else {
    $channel = 'signed'
    $certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
    if (!$certificate.HasPrivateKey) { throw 'Signing key unavailable.' }
}

function Protect-Artifact([string] $File) {
    if ($Development) { return }
    $signature = Set-AuthenticodeSignature -LiteralPath $File -Certificate $certificate -HashAlgorithm SHA256
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint) {
        throw "Signing failed for $File"
    }
}

function Assert-Amd64([string] $File) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($File))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'Invalid DOS header.' }
        $reader.BaseStream.Position = 60
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "$File is not an x64 PE file."
        }
    } finally { $reader.Dispose() }
}

$destination = [IO.Directory]::CreateDirectory($OutputDirectory).FullName
$stem = "AtdWin-$Version-x64-$channel"
$archive = Join-Path $destination "$stem.zip"
if (Test-Path -LiteralPath $archive) { throw 'Output already exists.' }
$stage = [IO.Directory]::CreateDirectory((Join-Path $destination ([guid]::NewGuid().ToString()))).FullName
try {
    $windows = Split-Path $PSScriptRoot -Parent
    $repo = Split-Path (Split-Path $windows -Parent) -Parent
    [IO.File]::Copy((Join-Path $repo 'LICENSE'),(Join-Path $stage 'LICENSE'))
    [IO.File]::Copy((Join-Path $windows 'README.md'),(Join-Path $stage 'README.md'))
    foreach ($area in @('perf','release')) {
        $folder = [IO.Directory]::CreateDirectory((Join-Path $stage $area)).FullName
        [IO.File]::Copy((Join-Path $windows "$area/README.md"),(Join-Path $folder 'README.md'))
    }
    if ($ThirdPartyNotices) {
        [IO.File]::Copy((Resolve-Path -LiteralPath $ThirdPartyNotices).Path,(Join-Path $stage 'THIRD-PARTY.txt'))
    }
    $files = [ordered]@{}
    foreach ($name in @('atd-win-host.exe','atd-win-service.exe','WebView2Loader.dll')) {
        $file = Join-Path $stage $name
        [IO.File]::Copy((Join-Path $BinaryDirectory $name),$file)
        Assert-Amd64 $file
        Protect-Artifact $file
        $files[$name] = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    }
    [void][IO.Directory]::CreateDirectory((Join-Path $stage 'browser-extension'))
    foreach ($name in @('browser-host.json','browser-extension/manifest.json','browser-extension/background.js',
                         'browser-extension/page.js','browser-extension/popup.html','browser-extension/popup.js','browser-extension/style.css',
                         'browser-extension/icon-16.png','browser-extension/icon-32.png','browser-extension/icon-64.png','browser-extension/icon-128.png')) {
        $file = Join-Path $stage $name
        [IO.File]::Copy((Join-Path $windows $name),$file)
        $files[$name] = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    }
    $extension = [IO.File]::ReadAllText((Join-Path $stage 'browser-extension/manifest.json')) | ConvertFrom-Json
    $browserHost = [IO.File]::ReadAllText((Join-Path $stage 'browser-host.json')) | ConvertFrom-Json
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $digest = $sha.ComputeHash([Convert]::FromBase64String($extension.key)) }
    finally { $sha.Dispose() }
    $hex = [BitConverter]::ToString($digest,0,16).Replace('-','')
    $id = -join ($hex.ToCharArray() | ForEach-Object { [char](97 + [Convert]::ToInt32([string]$_,16)) })
    if ($browserHost.name -cne 'com.junerdd.atd.windows' -or $browserHost.type -cne 'stdio' -or
        $browserHost.path -cne 'atd-win-service.exe' -or $browserHost.allowed_origins.Count -ne 1 -or
        $browserHost.allowed_origins[0] -cne "chrome-extension://$id/") {
        throw 'Browser extension ID or native host manifest mismatch.'
    }
    $manifest = [ordered]@{ schema=1; version=$Version; arch='x64'; channel=$channel; files=$files }
    $json = Join-Path $stage 'manifest.json'
    [IO.File]::WriteAllText($json,($manifest | ConvertTo-Json -Depth 4))
    $hash = (Get-FileHash -LiteralPath $json -Algorithm SHA256).Hash
    $source = Join-Path (Split-Path $PSScriptRoot -Parent) 'installer/install.ps1'
    $installer = Join-Path $stage 'install.ps1'
    $template = [IO.File]::ReadAllText($source)
    [IO.File]::WriteAllText($installer,$template.Replace('@MANIFEST_SHA256@',$hash),[Text.Encoding]::UTF8)
    Protect-Artifact $installer
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$archive)
    Get-FileHash -LiteralPath $archive -Algorithm SHA256
} finally { [IO.Directory]::Delete($stage,$true) }
