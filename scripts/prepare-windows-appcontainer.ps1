[CmdletBinding()]
param(
    [string[]] $Target = @("$env:SystemDrive\"),
    [string] $KranzPath = "$PSScriptRoot\..\target\debug\kranz.exe",
    [string] $ExpectedSha256
)

$ErrorActionPreference = 'Stop'

# Build and record the digest in an ordinary shell. Privileged preparation
# never invokes a compiler or searches PATH for a command.
if ($KranzPath -notmatch '^[A-Za-z]:[\\/]' -or [System.IO.Path]::GetFileName($KranzPath) -ne 'kranz.exe') {
    throw 'Pass -KranzPath with an absolute local path to a trusted kranz.exe.'
}
$exe = [System.IO.Path]::GetFullPath($KranzPath)
if (-not [System.IO.File]::Exists($exe)) {
    throw "Missing $exe. Build kranz.exe first in a non-elevated shell or supply -KranzPath to a trusted build."
}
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

# Keep the verified file open without write or delete sharing until the
# process returns. Both the script and executable belong in trusted folders.
$stream = [System.IO.File]::Open($exe, 'Open', 'Read', 'Read')
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $ExpectedSha256) {
        throw "SHA-256 mismatch for $exe. Verify the build before preparing this host."
    }
    & $exe @prepareArgs
    if ($LASTEXITCODE -ne 0) {
        throw "kranz sandbox-prepare failed with exit code $LASTEXITCODE"
    }
} finally {
    $stream.Dispose()
}
