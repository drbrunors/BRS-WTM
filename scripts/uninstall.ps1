<#
.SYNOPSIS
    Removes BRS WTM.

.DESCRIPTION
    Stops and removes the BRS WTM service (which rolls back every limit it
    applied) along with its blocked-program entries and firewall rules,
    deletes the Start Menu shortcut, removes the install directory from the
    machine PATH and deletes it. Configuration and usage history in
    %ProgramData%\BRSWTM are kept unless -RemoveData is given.

.PARAMETER InstallDir
    Directory BRS WTM was installed to. Default: C:\Program Files\BRS WTM.

.PARAMETER RemoveData
    Also delete %ProgramData%\BRSWTM (config, history, logs).
#>
[CmdletBinding()]
param(
    [ValidateNotNullOrEmpty()][string]$InstallDir = (Join-Path $env:ProgramFiles 'BRS WTM'),
    [switch]$RemoveData
)

$ErrorActionPreference = 'Stop'
$ServiceName = 'BRSWTM'

function Write-Step([string]$Message) {
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Test-InstalledShortcut([string]$Link, [string]$Gui) {
    if (-not (Test-Path -LiteralPath $Link -PathType Leaf)) { return $false }
    $shell = New-Object -ComObject WScript.Shell
    $shell.CreateShortcut($Link).TargetPath -ieq $Gui
}

function Get-InstallPathEntries {
    [Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';'
}

function Get-UninstallTarget([string]$Dir) {
    $full = [IO.Path]::GetFullPath($Dir)
    $dir = $full.TrimEnd('\', '/')
    if ($dir -ieq [IO.Path]::GetPathRoot($full).TrimEnd('\', '/')) {
        throw 'Choose the BRS WTM installation directory inside the drive or share.'
    }
    $exe = Join-Path $dir 'brswtm-service.exe'
    $gui = Join-Path $dir 'brswtm.exe'
    $link = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'BRS WTM.lnk'
    $registration = Get-CimInstance -ClassName Win32_Service -Filter "Name = '$ServiceName'"
    if ($registration) {
        $command = [Environment]::ExpandEnvironmentVariables($registration.PathName)
        if ($command -notmatch '^\s*(?:"([^"]+)"|([^\s"]+))(?=\s|$)') {
            throw 'Could not identify the registered BRS WTM service executable.'
        }
        $registered = if ($Matches[1]) { $Matches[1] } else { $Matches[2] }
        if ($registered -notmatch '^(?:[a-z]:[\\/]|\\\\)' -or
            [IO.Path]::GetFullPath($registered) -ine $exe) {
            throw 'The BRS WTM service is registered at a different path. Run the uninstaller for that installation.'
        }
    } elseif (Test-Path -LiteralPath $link) {
        if (-not (Test-InstalledShortcut $link $gui)) {
            throw 'The BRS WTM shortcut belongs to another installation.'
        }
    } elseif (-not (Get-InstallPathEntries | Where-Object { $_ -and $_.TrimEnd('\', '/') -ieq $dir })) {
        throw 'BRS WTM installation ownership could not be verified. Portable copies can be removed by deleting their own directory.'
    }
    $hasHelper = Test-Path -LiteralPath $exe -PathType Leaf
    if (-not $hasHelper -and ($registration -or (Test-Path -LiteralPath $gui))) {
        throw 'The BRS WTM cleanup binary is missing. Repair the installation before uninstalling.'
    }
    [pscustomobject]@{
        Directory = $dir
        Executable = $exe
        Gui = $gui
        Cli = Join-Path $dir 'brs.exe'
        Shortcut = $link
        HasService = [bool]$registration
        HasHelper = $hasHelper
    }
}

function Invoke-BrsWtmMaintenance([string]$Exe, [string]$Command) {
    $PSNativeCommandUseErrorActionPreference = $false
    & $Exe $Command
    if ($LASTEXITCODE -ne 0) {
        throw "BRS WTM $Command failed (exit code $LASTEXITCODE). Repair the installation or retry uninstall."
    }
}

function Remove-BrsWtmRegistration($Target) {
    if ($Target.HasService) {
        Write-Step 'Stopping and removing the BRS WTM service'
        # The service's uninstall command stops the service and runs cleanup.
        Invoke-BrsWtmMaintenance $Target.Executable uninstall
    } elseif ($Target.HasHelper) {
        # A retry after service deletion may still need to remove integration.
        Invoke-BrsWtmMaintenance $Target.Executable cleanup
    }
}

function Stop-TargetPrograms($Target) {
    Get-Process -Name 'brswtm', 'wtm' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -iin @($Target.Gui, $Target.Cli) } |
        Stop-Process -Force
}

function Remove-Tree([string]$Path, [string[]]$KeepUntilLast) {
    $item = Get-Item -LiteralPath $Path -Force
    if (-not $item.PSIsContainer) {
        Remove-Item -LiteralPath $item.FullName -Force
        return
    }
    # Remove a junction as a leaf. Windows PowerShell's recursive directory
    # removal can fail on a junction even when its parent can be removed.
    if (-not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        $deferred = @{}
        foreach ($child in Get-ChildItem -LiteralPath $item.FullName -Force) {
            if ($child.FullName -in $KeepUntilLast) {
                $deferred[$child.FullName] = $child.FullName
            } else {
                Remove-Tree $child.FullName
            }
        }
        foreach ($leaf in $KeepUntilLast) {
            if ($deferred.ContainsKey($leaf)) { Remove-Tree $deferred[$leaf] }
        }
    }
    [IO.Directory]::Delete($item.FullName, $false)
}

function Invoke-UninstallCopy([string]$Self, [string]$Dir, [switch]$RemoveData) {
    $copyDir = Join-Path $env:SystemRoot ('Temp\brswtm-uninstall-' + [Guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $copyDir
    $oldMarker = $env:BRSWTM_UNINSTALL_COPY
    try {
        $acl = New-Object Security.AccessControl.DirectorySecurity
        $acl.SetSecurityDescriptorSddlForm('O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)')
        Set-Acl -LiteralPath $copyDir -AclObject $acl
        $copy = Join-Path $copyDir 'uninstall.ps1'
        Copy-Item -LiteralPath $Self -Destination $copy -Force
        $env:BRSWTM_UNINSTALL_COPY = '1'
        $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $copy, '-InstallDir', $Dir)
        if ($RemoveData) { $arguments += '-RemoveData' }
        $PSNativeCommandUseErrorActionPreference = $false
        & powershell.exe @arguments | Out-Host
        return $LASTEXITCODE
    } finally {
        $env:BRSWTM_UNINSTALL_COPY = $oldMarker
        try { Remove-Tree $copyDir }
        catch { Write-Warning "Could not remove the temporary uninstaller at $copyDir." -WarningAction Continue }
    }
}

$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this script from an elevated PowerShell (Run as administrator).'
}

$target = Get-UninstallTarget $InstallDir
$InstallDir = $target.Directory

# When run from inside the install directory, continue from a temp copy so the
# directory can be deleted.
$self = $MyInvocation.MyCommand.Path
if ($self -and $self.StartsWith("$InstallDir\", [StringComparison]::OrdinalIgnoreCase) -and -not $env:BRSWTM_UNINSTALL_COPY) {
    # A fresh folder under the system's temp folder, which only SYSTEM and
    # administrators can reach: a fixed name in the user's temp folder could
    # be replaced by anything running as the user, then run elevated.
    exit (Invoke-UninstallCopy $self $InstallDir -RemoveData:$RemoveData)
}

Remove-BrsWtmRegistration $target
Stop-TargetPrograms $target

if (Test-Path -LiteralPath $InstallDir) {
    # A failed removal can be retried from the installed script and helper.
    Remove-Tree $InstallDir -KeepUntilLast @($target.Executable, (Join-Path $InstallDir 'uninstall.ps1'))
    Write-Step "Removed $InstallDir"
}

$data = [IO.Path]::GetFullPath((Join-Path $env:ProgramData 'BRSWTM'))
if ($RemoveData -and (Test-Path -LiteralPath $data)) {
    Remove-Tree $data
    Write-Step "Removed $data"
} elseif (Test-Path -LiteralPath $data) {
    Write-Host "Kept configuration and history in $data (use -RemoveData to delete)."
}

# Keep installation identity available while file removal can still fail.
if (Test-InstalledShortcut $target.Shortcut $target.Gui) {
    Remove-Item -LiteralPath $target.Shortcut -Force
    Write-Step 'Removed Start Menu shortcut'
}
$entries = @(Get-InstallPathEntries)
$parts = @($entries | Where-Object { -not $_ -or $_.TrimEnd('\', '/') -ine $InstallDir })
if ($parts.Count -ne $entries.Count) {
    [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'Machine')
}

Write-Host 'BRS WTM has been removed.' -ForegroundColor Green
