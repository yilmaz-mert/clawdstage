# Runs cargo inside an MSVC environment: ./scripts/cargo.ps1 test --workspace
# Quote a separator ('--'): PowerShell drops a bare one.
#
# If none is active, it loads vcvars64.bat from a Visual Studio install that really has the
# x64 C++ toolset. Otherwise rustc may pick a newer but incomplete one (LNK1104: msvcrt.lib).
$ErrorActionPreference = 'Stop'

if (-not $env:VCINSTALLDIR) {
    $installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
    $vswhere = Join-Path $installer 'vswhere.exe'
    $vcvars = $null
    if (Test-Path $vswhere) {
        $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) { $vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat' }
    }
    if ($vcvars -and (Test-Path $vcvars)) {
        $env:PATH = "$installer;$env:PATH"
        foreach ($line in (cmd.exe /d /s /c "`"$vcvars`" >nul 2>&1 && set")) {
            $eq = $line.IndexOf('=', 1)
            if ($eq -gt 0) {
                [Environment]::SetEnvironmentVariable($line.Substring(0, $eq), $line.Substring($eq + 1), 'Process')
            }
        }
    }
    else {
        Write-Warning 'No Visual Studio with the x64 C++ toolset found; running cargo without it.'
    }
}

$ErrorActionPreference = 'Continue'
& cargo @args
exit $LASTEXITCODE
