#requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Signed')]
param(
    [ValidateNotNullOrEmpty()] [string] $InstallDirectory,
    [ValidateSet('Install','Rollback','Uninstall','Verify')] [string] $Action = 'Install',
    [Parameter(Mandatory,ParameterSetName='Signed')] [ValidatePattern('^[0-9a-fA-F]{40}$')] [string] $TrustedThumbprint,
    [Parameter(Mandatory,ParameterSetName='Development')] [switch] $Development,
    [ValidatePattern('^[0-9a-fA-F]{32}$')] [string] $Snapshot
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$manifestHash = '@MANIFEST_SHA256@'
$names = @('atd-win-host.exe','atd-win-service.exe')
$payload = $names + @('manifest.json','install.ps1')
$extras = @('LICENSE','THIRD-PARTY.txt','README.md','release/README.md','perf/README.md')
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\AtdWin'
$channel = if ($Development) { 'development' } else { 'signed' }

function Get-BrowserFiles($Manifest) {
    @('browser-host.json','browser-extension/manifest.json','browser-extension/background.js',
      'browser-extension/page.js','browser-extension/popup.html','browser-extension/popup.js','browser-extension/style.css')
    # Older installations and rollback snapshots predate the extension icons.
    if ($Manifest.files.PSObject.Properties['browser-extension/icon-128.png']) {
        @('browser-extension/icon-16.png','browser-extension/icon-32.png','browser-extension/icon-64.png','browser-extension/icon-128.png')
    }
}

function Assert-Trusted([string] $File) {
    if ($Development) { return }
    $signature = Get-AuthenticodeSignature -LiteralPath $File
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $TrustedThumbprint) {
        throw "Untrusted publisher or invalid signature on $File"
    }
}

function Assert-Plain([string] $Path) {
    if ((Test-Path -LiteralPath $Path) -and
        ((Get-Item -Force -LiteralPath $Path).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing linked path $Path"
    }
}

function Read-Package([string] $Folder) {
    Assert-Plain $Folder
    $scriptFile = Join-Path $Folder 'install.ps1'
    Assert-Plain $scriptFile
    Assert-Trusted $scriptFile
    $scriptText = [IO.File]::ReadAllText($scriptFile)
    if ($scriptText -notmatch '(?m)^\$manifestHash = ''([A-F0-9]{64})''\r?$') { throw 'Unpackaged installer.' }
    $expected = $Matches[1]
    if ($Folder -eq $PSScriptRoot -and $expected -ne $manifestHash) { throw 'Installer changed during verification.' }
    $json = Join-Path $Folder 'manifest.json'
    Assert-Plain $json
    if ((Get-FileHash -LiteralPath $json -Algorithm SHA256).Hash -ne $expected) { throw 'Manifest hash mismatch.' }
    $manifest = [IO.File]::ReadAllText($json) | ConvertFrom-Json
    if ($manifest.schema -ne 1 -or $manifest.channel -ne $channel -or $manifest.arch -ne 'x64') {
        throw 'Wrong package channel, architecture or schema.'
    }
    $required = $names
    if ($manifest.files.PSObject.Properties['WebView2Loader.dll']) {
        $required += 'WebView2Loader.dll'
    } elseif ([version]$manifest.version -ge [version]'0.1.4') {
        throw 'Missing WebView2 loader.'
    }
    $artifacts = $required
    if ($manifest.files.PSObject.Properties['browser-host.json'] -or [version]$manifest.version -ge [version]'0.1.18') {
        Assert-Plain (Join-Path $Folder 'browser-extension')
        $artifacts += (Get-BrowserFiles $manifest)
    }
    foreach ($name in $artifacts) {
        $file = Join-Path $Folder $name
        Assert-Plain $file
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $manifest.files.$name) {
            throw "Damaged payload $name"
        }
        if ($name -in $required) { Assert-Trusted $file }
    }
    return [version]$manifest.version
}

function Copy-Tree([string] $Source,[string] $Destination,[bool] $DataRoot = $true,$ProgressState = $null) {
    Assert-Plain $Source
    [void][IO.Directory]::CreateDirectory($Destination)
    $outer = $null -eq $ProgressState
    if ($outer) {
        $ProgressState = @{Files=0; Bytes=0L; Clock=[Diagnostics.Stopwatch]::StartNew()}
        Write-Progress -Activity 'Copying Piu data' -Status 'Preparing files'
    }
    foreach ($item in Get-ChildItem -Force -LiteralPath $Source) {
        # Skip only the host-owned WebView2 profile, never nested user folders.
        if ($DataRoot -and $item.PSIsContainer -and $item.Name -ieq 'WebView2') { continue }
        Assert-Plain $item.FullName
        $target = Join-Path $Destination $item.Name
        if ($item.PSIsContainer) { Copy-Tree $item.FullName $target $false $ProgressState }
        else {
            [IO.File]::Copy($item.FullName,$target)
            $ProgressState.Files++
            $ProgressState.Bytes += $item.Length
            if ($ProgressState.Clock.ElapsedMilliseconds -ge 500) {
                $status = '{0} files copied ({1:N1} MB)' -f $ProgressState.Files,($ProgressState.Bytes / 1MB)
                Write-Progress -Activity 'Copying Piu data' -Status $status
                $ProgressState.Clock.Restart()
            }
        }
    }
    if ($outer) { Write-Progress -Activity 'Copying Piu data' -Completed }
}

function Update-Shortcut {
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($shortcut)
    $link.TargetPath = $exe
    $link.WorkingDirectory = $active
    $link.Save()
}

function Register-Uninstaller {
    $scriptPath = Join-Path $active 'install.ps1'
    $mode = if ($Development) { '-Development' } else { "-TrustedThumbprint $TrustedThumbprint" }
    $powershell = Join-Path $PSHOME 'powershell.exe'
    if (!(Test-Path -LiteralPath $powershell)) { $powershell = Join-Path $PSHOME 'pwsh.exe' }
    $command = '"' + $powershell + '" -NoProfile -ExecutionPolicy RemoteSigned -File "' + $scriptPath + '" -Action Uninstall ' + $mode
    [void](New-Item -Path $uninstallKey -Force)
    $values = @{DisplayName='Piu'; DisplayVersion=$version.ToString(); DisplayIcon=$exe; UninstallString=$command; InstallLocation=$active}
    foreach ($item in $values.GetEnumerator()) {
        [void](New-ItemProperty -LiteralPath $uninstallKey -Name $item.Key -Value $item.Value -PropertyType String -Force)
    }
}

function Update-FileMenus {
    try {
        # Older rollback snapshots may only support image actions.
        $script = if ($Action -ne 'Uninstall') { [IO.File]::ReadAllText((Join-Path $active 'install.ps1')) } else { '' }
        $verbPath = 'Software\Classes\*\shell\AtdWin.ProcessFile'
        $user = [Microsoft.Win32.Registry]::CurrentUser
        $fileArgs = ' --selection-file "%1"'
        $universal = $script.Contains($fileArgs)
        if ($universal) {
            $verb = $user.CreateSubKey($verbPath)
            try {
                $verb.SetValue('MultiSelectModel','Single')
                $verb.SetValue('Icon','"'+$exe+'",0')
                $verb.SetValue('MUIVerb','Piu')
                $cmd = $verb.CreateSubKey('command')
                try { $cmd.SetValue('', '"'+$exe+'"'+$fileArgs) } finally { $cmd.Dispose() }
            } finally { $verb.Dispose() }
        } else {
            $user.DeleteSubKeyTree($verbPath, $false)
        }
        $menus = @(
            @{ Verb='TranslateImage'; Args=' --selection-image "%1"'; Extensions=@('png','jpg','jpeg','webp') }
            @{ Verb='ProcessText'; Args=' --selection-text "%1"'; Extensions=@('txt','md','markdown','json','csv','tsv','log','xml','yaml','yml','js','ts','jsx','tsx','py','rs','sql','html','css') }
        )
        # Keep the script ASCII for Windows PowerShell 5.1 without a UTF-8 BOM.
        $label = [regex]::Unescape('\u7528 Piu \u7ffb\u8bd1\u6216\u89e3\u91ca')
        foreach ($menu in $menus) {
            $command = '"' + $exe + '"' + $menu.Args
            foreach ($extension in $menu.Extensions) {
                $key = "HKCU:\Software\Classes\SystemFileAssociations\.$extension\shell\AtdWin.$($menu.Verb)"
                if ($universal -or !$script.Contains($menu.Args)) {
                    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
                    continue
                }
                [void](New-Item -Path "$key\command" -Force)
                Set-Item -LiteralPath "$key\command" -Value $command
                $values = @{MultiSelectModel='Single'; Icon=('"'+$exe+'",0'); MUIVerb=$label}
                foreach ($item in $values.GetEnumerator()) {
                    [void](New-ItemProperty -LiteralPath $key -Name $item.Key -Value $item.Value -PropertyType String -Force)
                }
            }
        }
    } catch {
        Write-Warning "Could not update the Piu file menus. $_"
    }
}

function Update-BrowserHost {
    $path = Join-Path $active 'browser-host.json'
    $register = $Action -ne 'Uninstall' -and (Test-Path -LiteralPath $path)
    foreach ($vendor in @('Google\Chrome', 'Microsoft\Edge')) {
        $key = "HKCU:\Software\$vendor\NativeMessagingHosts\com.junerdd.atd.windows"
        if ($register) {
            [void](New-Item -Path $key -Force)
            Set-Item -LiteralPath $key -Value $path
        } elseif ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -eq $path) {
            Remove-Item -LiteralPath $key -Force
        }
    }
}

function Resolve-InstallDirectory {
    $default = Join-Path $env:LOCALAPPDATA 'Programs\AtdWin'
    if (-not (Test-Path -LiteralPath (Join-Path $default 'current'))) { $default = Join-Path $env:LOCALAPPDATA 'Programs\Atd' }
    if (-not (Test-Path -LiteralPath (Join-Path $default 'current'))) { $default = Join-Path $env:LOCALAPPDATA 'Programs\Piu' }
    $registered = Get-ItemPropertyValue -LiteralPath $uninstallKey -Name InstallLocation -ErrorAction SilentlyContinue
    $found = if ($registered) { [IO.Path]::GetDirectoryName($registered) } else { $default }
    if ($registered -and [IO.Path]::GetFileName($registered) -ne 'current') { throw 'Invalid installation record.' }
    if ($InstallDirectory -and $InstallDirectory -notmatch '^[A-Za-z]:[\\/]') { throw 'Use an absolute local installation directory.' }
    $candidate = if ($InstallDirectory) { $InstallDirectory } else { $found }
    $path = [IO.Path]::GetFullPath($candidate).TrimEnd('\')
    if ($path -notmatch '^[A-Za-z]:\\[^:]' -or $path.Substring(2).Contains(':') -or
        [IO.DriveInfo]::new([IO.Path]::GetPathRoot($path)).DriveType -ne 'Fixed') {
        throw 'Choose a folder on a local fixed drive.'
    }
    $reserved = @('AtdWin','AtdWin-Backups','AtdWin-Work') | ForEach-Object { Join-Path $env:LOCALAPPDATA $_ }
    foreach ($directory in @($reserved) + $piu) {
        $excluded = $directory + '\'
        if (($path + '\').StartsWith($excluded,[StringComparison]::OrdinalIgnoreCase) -or
            $excluded.StartsWith(($path + '\'),[StringComparison]::OrdinalIgnoreCase)) {
            throw 'Keep the application separate from its data and work directories.'
        }
    }
    for ($item = [IO.DirectoryInfo]::new($path); $null -ne $item; $item = $item.Parent) { Assert-Plain $item.FullName }
    if ($path -ne $found -and (Test-Path -LiteralPath (Join-Path $found 'current'))) {
        throw "Use the installed directory $found or uninstall before changing locations. Uninstall preserves data."
    }
    if ((Test-Path -LiteralPath $path) -and !(Test-Path -LiteralPath (Join-Path $path 'current'))) {
        $retained = @('install.lock','snapshots','gateway-policy.json','desktop.ini','Thumbs.db')
        foreach ($entry in Get-ChildItem -LiteralPath $path -Force) {
            if ($entry.Name -notin $retained) { throw 'Choose a separate empty installation directory.' }
        }
    }
    return $path
}

function Invoke-Change {
    if (Get-Process -Name 'atd-win-host','atd-win-service' -ErrorAction SilentlyContinue) {
        throw 'Exit Piu and disconnect the browser extension first.'
    }
    foreach ($item in @($root,$active,$history,$data,$dataHistory,$piu,$shortcut)) { Assert-Plain $item }
    $existing = Test-Path -LiteralPath $active
    if ($existing) { $oldVersion = Read-Package $active }
    if ($Action -eq 'Uninstall') {
        if (!$existing) { throw 'Piu is not installed.' }
        $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
        $command = Get-ItemPropertyValue -LiteralPath $run -Name Atd -ErrorAction SilentlyContinue
        if ($command -eq ('"' + $exe + '" --tray')) { Remove-ItemProperty -LiteralPath $run -Name Atd }
        [IO.File]::Delete($shortcut)
        Update-BrowserHost
        $remove = $payload + $extras + @('WebView2Loader.dll')
        $package = [IO.File]::ReadAllText((Join-Path $active 'manifest.json')) | ConvertFrom-Json
        if ($package.files.PSObject.Properties['browser-host.json']) { $remove += (Get-BrowserFiles $package) }
        foreach ($name in $remove) {
            $path = Join-Path $active $name
            Assert-Plain (Split-Path $path -Parent)
            if (Test-Path -LiteralPath $path) { [IO.File]::Delete($path) }
        }
        foreach ($folder in @('release','perf','browser-extension')) {
            $path = Join-Path $active $folder
            if ((Test-Path -LiteralPath $path) -and !(Get-ChildItem -LiteralPath $path -Force)) { [IO.Directory]::Delete($path) }
        }
        if (Test-Path -LiteralPath $uninstallKey) { Remove-Item -LiteralPath $uninstallKey -Force }
        $policy = Join-Path $active 'gateway-policy.json'
        if (Test-Path -LiteralPath $policy) {
            Assert-Plain $policy
            $retained = Join-Path $root 'gateway-policy.json'
            Assert-Plain $retained
            [IO.File]::Copy($policy,$retained,$true)
            [IO.File]::Delete($policy)
        }
        if (!(Get-ChildItem -LiteralPath $active -Force)) { [IO.Directory]::Delete($active) }
        Update-FileMenus
        Write-Output "Removed active binaries. Retained user data, credentials and recovery copies in $root, $piu, $data and $dataHistory."
        return
    }
    $source = $PSScriptRoot
    $appOnly = $false
    if ($Action -eq 'Rollback') {
        if (!$Snapshot -or !$existing) { throw 'Rollback requires an installation and a snapshot ID.' }
        $restore = Join-Path $history $Snapshot
        Assert-Plain $restore
        $source = Join-Path $restore 'app'
        $version = Read-Package $source
        if (!(Test-Path -LiteralPath (Join-Path $restore 'complete'))) { throw 'Incomplete snapshot.' }
        $appOnly = Test-Path -LiteralPath (Join-Path $restore 'app-only')
        if ($appOnly -and $version -ne $oldVersion) {
            throw 'This snapshot contains only application files. Select a full upgrade snapshot to change versions.'
        }
    } elseif ($existing -and $version -lt $oldVersion) {
        throw 'Use the same or a newer package, or select a rollback snapshot.'
    } elseif ($existing -and $version -eq $oldVersion) {
        $appOnly = $true
    }

    $id = [guid]::NewGuid().ToString('N')
    $stage = Join-Path $root "stage-$id"
    [void][IO.Directory]::CreateDirectory($stage)
    $copy = $payload
    $metadata = [IO.File]::ReadAllText((Join-Path $source 'manifest.json')) | ConvertFrom-Json
    if ($metadata.files.PSObject.Properties['WebView2Loader.dll']) { $copy += 'WebView2Loader.dll' }
    if ($metadata.files.PSObject.Properties['browser-host.json']) {
        $copy += (Get-BrowserFiles $metadata)
        [void][IO.Directory]::CreateDirectory((Join-Path $stage 'browser-extension'))
    }
    foreach ($name in $copy) { [IO.File]::Copy((Join-Path $source $name),(Join-Path $stage $name)) }
    foreach ($name in $extras) {
        $from = Join-Path $source $name
        if (Test-Path -LiteralPath $from) {
            Assert-Plain (Split-Path $from -Parent)
            Assert-Plain $from
            $to = Join-Path $stage $name
            [void][IO.Directory]::CreateDirectory((Split-Path $to -Parent))
            [IO.File]::Copy($from,$to)
        }
    }
    [void](Read-Package $stage)
    $policy = Join-Path $(if ($existing) { $active } else { $root }) 'gateway-policy.json'
    if (Test-Path -LiteralPath $policy) {
        Assert-Plain $policy
        [IO.File]::Copy($policy,(Join-Path $stage 'gateway-policy.json'))
    }

    $saved = Join-Path $history $id
    $previous = Join-Path $saved 'app'
    # Keep data snapshots on the local profile volume. The application may be installed on a different drive.
    $savedData = Join-Path $dataHistory $id
    $restoreData = Join-Path $dataHistory "restore-$id"
    $savedPiu = Join-Path $dataHistory "$id-piu"
    $restorePiu = Join-Path $env:USERPROFILE ".piu-restore-$id"
    $wasPresent = Test-Path -LiteralPath $data
    $restoreUserData = $Action -eq 'Rollback' -and !$appOnly
    if ($existing) {
        [void][IO.Directory]::CreateDirectory($saved)
        if ($appOnly) {
            [IO.File]::WriteAllText((Join-Path $saved 'app-only'),'')
            Write-Output 'Saving the previous application only. User data stays in place.'
        } else {
            [void][IO.Directory]::CreateDirectory($dataHistory)
        }
        if (!$appOnly -and !$restoreUserData -and $wasPresent) { Copy-Tree $data $savedData }
    }
    if ($restoreUserData) {
        $oldData = Join-Path $dataHistory $Snapshot
        if (!(Test-Path -LiteralPath $oldData)) { $oldData = Join-Path $restore 'data' }
        if (Test-Path -LiteralPath $oldData) { Copy-Tree $oldData $restoreData }
        $oldPiu = Join-Path $dataHistory "$Snapshot-piu"
        if (Test-Path -LiteralPath $oldPiu) { Copy-Tree $oldPiu $restorePiu $false }
    }
    $restoreProfile = $restoreUserData -and (Test-Path -LiteralPath $restorePiu)
    $sameVolume = [IO.Path]::GetPathRoot($piu) -eq [IO.Path]::GetPathRoot($savedPiu)
    $previousPiu = if ($sameVolume) { $savedPiu } else { Join-Path $env:USERPROFILE ".piu-previous-$id" }
    if ($existing -and !$appOnly -and !$restoreProfile -and (Test-Path -LiteralPath $piu)) { Copy-Tree $piu $savedPiu $false }
    $switched = $false
    $restored = $false
    $movedPiu = $false
    $restoredPiu = $false
    try {
        if ($existing) { [IO.Directory]::Move($active,$previous) }
        if ($restoreUserData -and (Test-Path -LiteralPath $restoreData)) {
            if ($wasPresent) { [IO.Directory]::Move($data,$savedData) }
            [IO.Directory]::Move($restoreData,$data)
            $restored = $true
        }
        # Stage on the profile volume even when LOCALAPPDATA is redirected.
        if ($restoreProfile) {
            if (Test-Path -LiteralPath $piu) {
                [IO.Directory]::Move($piu,$previousPiu)
                $movedPiu = $true
                if (!$sameVolume) { Copy-Tree $previousPiu $savedPiu $false }
            }
            [IO.Directory]::Move($restorePiu,$piu)
            $restoredPiu = $true
        }
        [IO.Directory]::Move($stage,$active)
        $switched = $true
        Update-Shortcut
        Register-Uninstaller
        Update-BrowserHost
        if ($existing) {
            [IO.File]::WriteAllText((Join-Path $saved 'complete'),$oldVersion.ToString())
            Write-Output "Snapshot $id saved for version $oldVersion"
        }
    } catch {
        if ($switched) { [IO.Directory]::Move($active,$stage) }
        if ($restoredPiu) { [IO.Directory]::Move($piu,$restorePiu) }
        if ($movedPiu) { [IO.Directory]::Move($previousPiu,$piu) }
        if ($restored) { [IO.Directory]::Move($data,$restoreData) }
        if ($restoreUserData -and (Test-Path -LiteralPath $savedData)) { [IO.Directory]::Move($savedData,$data) }
        if (Test-Path -LiteralPath $previous) { [IO.Directory]::Move($previous,$active) }
        if ($existing) {
            $version = $oldVersion
            Update-Shortcut
            Register-Uninstaller
        } else {
            [IO.File]::Delete($shortcut)
            if (Test-Path -LiteralPath $uninstallKey) { Remove-Item -LiteralPath $uninstallKey -Force }
        }
        Update-BrowserHost
        throw
    }
    # Only redirected profiles needed an extra copy on the original volume.
    if ($movedPiu -and !$sameVolume) {
        try { [IO.Directory]::Delete($previousPiu,$true) }
        catch { Write-Warning "Retained the extra rollback copy at $previousPiu." }
    }
    Update-FileMenus
    Write-Output "Installed Piu $version at $active"
    if (Test-Path -LiteralPath (Join-Path $active 'browser-host.json')) {
        Write-Output "Chrome or Edge > Extensions > Developer mode > Load unpacked > $(Join-Path $active 'browser-extension')"
    }
}

$version = Read-Package $PSScriptRoot
if ($Action -eq 'Verify') { Write-Output "Verified $version $channel"; return }
if ($env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -or
    [Environment]::OSVersion.Version.Build -lt 19045) { throw 'Use 64-bit PowerShell on Windows 10 22H2 x64 or later.' }
$piu = Join-Path $env:USERPROFILE '.piu'
$root = Resolve-InstallDirectory
$active = Join-Path $root 'current'
$exe = Join-Path $active 'atd-win-host.exe'
$data = Join-Path $env:LOCALAPPDATA 'AtdWin'
$history = Join-Path $root 'snapshots'
$dataHistory = Join-Path $env:LOCALAPPDATA 'AtdWin-Backups'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Piu.lnk'
Assert-Plain $root
[void][IO.Directory]::CreateDirectory($root)
Assert-Plain (Join-Path $root 'install.lock')
$lock = [IO.File]::Open((Join-Path $root 'install.lock'),'OpenOrCreate','ReadWrite','None')
try { Invoke-Change } finally { $lock.Dispose() }
