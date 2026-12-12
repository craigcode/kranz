# Run on Windows without touching any host ACLs. A renamed Node binary
# interprets the fixed subcommand as a local script and prints its arguments.
$ErrorActionPreference = 'Stop'
$fixture = Join-Path ([System.IO.Path]::GetTempPath()) ("kranz host " + [guid]::NewGuid())
$wrapper = Join-Path $fixture 'scripts\prepare-windows-appcontainer.ps1'
$exe = Join-Path $fixture 'target\debug\kranz.exe'

function Assert-PreparationRefused([hashtable] $Options, [string] $Pattern) {
    try {
        & $wrapper @Options
    } catch {
        if ($_.Exception.Message -match $Pattern) { return }
        throw
    }
    throw "Expected preparation to fail with '$Pattern'."
}

New-Item -Path $fixture -ItemType Directory | Out-Null
try {
    New-Item -Path (Split-Path $wrapper), (Split-Path $exe) -ItemType Directory | Out-Null
    Copy-Item -LiteralPath "$PSScriptRoot\prepare-windows-appcontainer.ps1" -Destination $wrapper
    Assert-PreparationRefused @{} 'non-elevated shell'
    Copy-Item -LiteralPath (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source -Destination $exe
    $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    Assert-PreparationRefused @{ KranzPath = 'kranz.exe' } 'absolute local path'
    Assert-PreparationRefused @{ KranzPath = $exe } 'ExpectedSha256'
    Assert-PreparationRefused @{ ExpectedSha256 = ('0' * 64) } 'SHA-256 mismatch'
    Assert-PreparationRefused @{ ExpectedSha256 = $hash; Target = 'C:\not-a-root' } 'local drive root'

    Push-Location -LiteralPath $fixture
    try {
        Set-Content -LiteralPath 'sandbox-prepare' -Encoding ascii -Value 'console.log(process.argv.slice(2).join(" "))'
        $result = & $wrapper -ExpectedSha256 $hash -Target @('D:\', 'C:\', 'D:\')
        if ($result -ne '--target C:\ --target D:\') { throw "Unexpected arguments: $result" }
        $result = & $wrapper -KranzPath $exe -ExpectedSha256 $hash -Target 'C:\'
        if ($result -ne '--target C:\') { throw "Unexpected arguments: $result" }
    } finally {
        Pop-Location
    }
} finally {
    Remove-Item -LiteralPath $fixture -Recurse -Force
}
