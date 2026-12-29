[CmdletBinding()]
param(
    [string[]] $Target = @("$env:SystemDrive\"),
    [string] $KranzPath = "$PSScriptRoot\..\target\debug\kranz.exe",
    [string] $ExpectedSha256
)

$ErrorActionPreference = 'Stop'

function Assert-NoReparsePoint([string] $Path) {
    $probe = [System.IO.Path]::GetFullPath($Path).TrimEnd('\')
    if ($probe -match '\A[A-Za-z]:\z') {
        $probe = "$probe\"
    }
    while ($probe) {
        if (([System.IO.File]::GetAttributes($probe) -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw "Refusing reparse point in path: $probe"
        }
        $parent = [System.IO.Path]::GetDirectoryName($probe)
        if (-not $parent -or $parent -eq $probe) {
            break
        }
        $probe = $parent
    }
}

# Build and record the digest in an ordinary shell. Privileged preparation
# never invokes a compiler or searches PATH for a command.
if ($KranzPath -notmatch '^[A-Za-z]:[\\/]' -or [System.IO.Path]::GetFileName($KranzPath) -ne 'kranz.exe') {
    throw 'Pass -KranzPath with an absolute local path to a trusted kranz.exe.'
}
$exe = [System.IO.Path]::GetFullPath($KranzPath)
if (-not [System.IO.File]::Exists($exe)) {
    throw "Missing $exe. Build kranz.exe first in a non-elevated shell or supply -KranzPath to a trusted build."
}
Assert-NoReparsePoint $exe
if ($ExpectedSha256 -notmatch '\A[0-9a-fA-F]{64}\z') {
    throw 'Pass -ExpectedSha256 with the SHA-256 of the trusted executable recorded before elevation.'
}
if (-not $Target) {
    throw 'AppContainer host preparation requires at least one local drive root.'
}
$prepareArgs = @('sandbox-prepare')
foreach ($root in ($Target | Sort-Object -Unique)) {
    if ($root -notmatch '\A[A-Za-z]:\\\z') {
        throw "AppContainer host preparation target must be a local drive root (X:\): $root"
    }
    $prepareArgs += @('--target', $root)
}

# Verify the digest directly on an open handle, then copy those exact verified
# bytes into an isolated ACL-restricted directory before execution so neither
# reparse-point redirection nor sibling DLL planting in the build folder can
# influence the elevated process.
$stream = [System.IO.File]::Open($exe, 'Open', 'Read', 'Read')
$stageDir = $null
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $ExpectedSha256) {
        throw "SHA-256 mismatch for $exe. Verify the build before preparing this host."
    }
    $stream.Position = 0

    $identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
    try {
        $principal = [System.Security.Principal.WindowsPrincipal]::new($identity)
        $isAdmin = $principal.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)
        $stageBase = if ($isAdmin -and $env:SystemRoot) {
            Join-Path $env:SystemRoot 'Temp'
        } else {
            [System.IO.Path]::GetTempPath()
        }
        $stageBase = [System.IO.Path]::GetFullPath($stageBase)
        Assert-NoReparsePoint $stageBase

        $dirSecurity = [System.Security.AccessControl.DirectorySecurity]::new()
        $dirSecurity.SetAccessRuleProtection($true, $false)
        $inherit = [System.Security.AccessControl.InheritanceFlags]::ContainerInherit -bor [System.Security.AccessControl.InheritanceFlags]::ObjectInherit
        $prop = [System.Security.AccessControl.PropagationFlags]::None
        $allow = [System.Security.AccessControl.AccessControlType]::Allow
        $full = [System.Security.AccessControl.FileSystemRights]::FullControl
        $systemSid = [System.Security.Principal.SecurityIdentifier]::new([System.Security.Principal.WellKnownSidType]::LocalSystemSid, $null)
        $adminsSid = [System.Security.Principal.SecurityIdentifier]::new([System.Security.Principal.WellKnownSidType]::BuiltinAdministratorsSid, $null)
        $dirSecurity.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($systemSid, $full, $inherit, $prop, $allow))
        $dirSecurity.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($adminsSid, $full, $inherit, $prop, $allow))
        if (-not $isAdmin) {
            $dirSecurity.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($identity.User, $full, $inherit, $prop, $allow))
        }
    } finally {
        $identity.Dispose()
    }

    $candidate = Join-Path $stageBase ("kranz-prepare-" + [guid]::NewGuid().ToString('N'))
    if (Test-Path -LiteralPath $candidate) {
        throw "Refusing pre-existing staging directory: $candidate"
    }
    if ('System.IO.FileSystemAclExtensions' -as [type]) {
        [void][System.IO.FileSystemAclExtensions]::CreateDirectory($dirSecurity, $candidate)
    } else {
        [void][System.IO.Directory]::CreateDirectory($candidate, $dirSecurity)
    }
    $stageDir = $candidate
    Assert-NoReparsePoint $stageDir

    $stagedExe = Join-Path $stageDir 'kranz.exe'
    $outStream = [System.IO.File]::Open(
        $stagedExe,
        [System.IO.FileMode]::CreateNew,
        [System.IO.FileAccess]::Write,
        [System.IO.FileShare]::None
    )
    try {
        $stream.CopyTo($outStream)
        $outStream.Flush()
    } finally {
        $outStream.Dispose()
    }

    & $stagedExe @prepareArgs
    if ($LASTEXITCODE -ne 0) {
        throw "kranz sandbox-prepare failed with exit code $LASTEXITCODE"
    }
} finally {
    $stream.Dispose()
    if ($stageDir -and (Test-Path -LiteralPath $stageDir)) {
        Remove-Item -LiteralPath $stageDir -Recurse -Force
    }
}
