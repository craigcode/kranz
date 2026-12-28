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

    $junctionDir = Join-Path $fixture 'junction-target'
    New-Item -Path $junctionDir -ItemType Junction -Target (Split-Path -Parent $exe) | Out-Null
    try {
        $junctionExe = Join-Path $junctionDir 'kranz.exe'
        Assert-PreparationRefused @{ KranzPath = $junctionExe; ExpectedSha256 = $hash; Target = 'C:\' } 'reparse point'
    } finally {
        [System.IO.Directory]::Delete($junctionDir)
    }

    $identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
    try {
        $isAdmin = [System.Security.Principal.WindowsPrincipal]::new($identity).IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)
    } finally {
        $identity.Dispose()
    }
    if ($isAdmin) {
        $linkDir = Join-Path $fixture 'link-target'
        New-Item -Path $linkDir -ItemType Directory | Out-Null
        $linkExe = Join-Path $linkDir 'kranz.exe'
        New-Item -Path $linkExe -ItemType SymbolicLink -Target $exe | Out-Null
        try {
            Assert-PreparationRefused @{ KranzPath = $linkExe; ExpectedSha256 = $hash; Target = 'C:\' } 'reparse point'
        } finally {
            [System.IO.File]::Delete($linkExe)
        }
    }

    Push-Location -LiteralPath $fixture
    try {
        Set-Content -LiteralPath 'sandbox-prepare' -Encoding ascii -Value 'console.log(process.argv.slice(2).join(" "))'
        $result = & $wrapper -ExpectedSha256 $hash -Target @('D:\', 'C:\', 'D:\')
        if ($result -ne '--target C:\ --target D:\') { throw "Unexpected arguments: $result" }
        $result = & $wrapper -KranzPath $exe -ExpectedSha256 $hash -Target 'C:\'
        if ($result -ne '--target C:\') { throw "Unexpected arguments: $result" }

        Set-Content -LiteralPath 'sandbox-prepare' -Encoding ascii -Value 'console.log(process.execPath)'
        $executed = ((& $wrapper -KranzPath $exe -ExpectedSha256 $hash -Target 'C:\') | Out-String).Trim()
        if ([string]::Equals($executed, $exe, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "Expected staged execution away from source path $exe"
        }
        if ([System.IO.Path]::GetFileName($executed) -ne 'kranz.exe') {
            throw "Expected staged binary to be named kranz.exe, got $executed"
        }
        if (Test-Path -LiteralPath (Split-Path -Parent $executed)) {
            throw "Expected isolated staging directory to be removed after execution: $executed"
        }
    } finally {
        Pop-Location
    }
} finally {
    Remove-Item -LiteralPath $fixture -Recurse -Force
}
