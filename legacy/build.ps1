$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$outDir = Join-Path $root "bin\Debug"
$outFile = Join-Path $outDir "reblessTerm.exe"
$legacyOutFile = Join-Path $outDir "SerialTcpUdpTester.exe"
$compiler = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\MSBuild\Current\Bin\Roslyn\csc.exe"

if (-not (Test-Path $compiler)) {
    $compiler = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
}

if (-not (Test-Path $compiler)) {
    throw "C# compiler was not found. Install Visual Studio Build Tools or .NET Framework developer tools."
}

New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Remove-Item -LiteralPath $legacyOutFile -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath "$legacyOutFile.config" -Force -ErrorAction SilentlyContinue

$windowsWinmd = "C:\Program Files (x86)\Windows Kits\10\UnionMetadata\10.0.26100.0\Windows.winmd"
$winRtRuntime = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\System.Runtime.WindowsRuntime.dll"
$ixxatLib = Join-Path $root "packages\Ixxat.Vci4.4.1.12\lib\net40"
$ixxatBuild = Join-Path $root "packages\Ixxat.Vci4.4.1.12\build\net40"
$ixxatVciDll = Join-Path $ixxatLib "Ixxat.Vci4.dll"
$ixxatContractDll = Join-Path $ixxatLib "Ixxat.Vci4.Contract.dll"

& $compiler `
    /nologo `
    /target:winexe `
    /out:$outFile `
    /r:System.dll `
    /r:System.Core.dll `
    /r:System.Configuration.dll `
    /r:System.Drawing.dll `
    /r:System.Windows.Forms.dll `
    /r:System.Xml.dll `
    /r:System.Numerics.dll `
    /r:System.Runtime.dll `
    /r:System.Runtime.InteropServices.WindowsRuntime.dll `
    /r:$winRtRuntime `
    /r:$windowsWinmd `
    /r:$ixxatVciDll `
    /r:$ixxatContractDll `
    (Join-Path $root "Program.cs") `
    (Join-Path $root "MainForm.cs")

if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

Copy-Item -Path (Join-Path $root "App.config") -Destination "$outFile.config" -Force
Copy-Item -Path $ixxatVciDll -Destination $outDir -Force
Copy-Item -Path $ixxatContractDll -Destination $outDir -Force
if ([Environment]::Is64BitProcess) {
    $vcinetDir = Join-Path $outDir "vcinet\x64"
    New-Item -ItemType Directory -Force -Path $vcinetDir | Out-Null
    Copy-Item -Path (Join-Path $ixxatBuild "x64\vcinet.x64.dll") -Destination $vcinetDir -Force
    Copy-Item -Path (Join-Path $ixxatBuild "x64\vcinet.x64.dll") -Destination (Join-Path $vcinetDir "vcinetx64.dll") -Force
} else {
    $vcinetDir = Join-Path $outDir "vcinet\x86"
    New-Item -ItemType Directory -Force -Path $vcinetDir | Out-Null
    Copy-Item -Path (Join-Path $ixxatBuild "x86\vcinet.x86.dll") -Destination $vcinetDir -Force
    Copy-Item -Path (Join-Path $ixxatBuild "x86\vcinet.x86.dll") -Destination (Join-Path $vcinetDir "vcinetx86.dll") -Force
}
Write-Host "Built $outFile"
