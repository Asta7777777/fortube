param([switch]$Test)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$null = New-Item out -ItemType Directory -Force
$version = (Get-Content VERSION -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a semantic version in VERSION' }
@"
#define FT_VERSION "$version"
#define FT_VERSION_W L"$version"
#define FT_DIGITS $($version.Replace('.',',')),0
"@ | Set-Content out/version.h -Encoding ascii

# Match the 64-bit GCC toolchain supplied on GitHub's Windows runners.
$roots = @('C:\msys64\ucrt64\bin','C:\msys64\mingw64\bin','C:\mingw64\bin')
$compiler = Get-Command g++.exe -ErrorAction SilentlyContinue
if ($compiler) { $roots += (Split-Path $compiler.Source) }
$bin = $roots | Where-Object { (Test-Path "$_\g++.exe") -and (Test-Path "$_\windres.exe") } | Select-Object -First 1
if (!$bin) { throw 'Install 64-bit MinGW-w64 GCC with g++ and windres (MSYS2 UCRT64).' }
$env:PATH = "$bin;$env:PATH"
function Assert-BuildStep([string]$name) {
    if ($LASTEXITCODE -ne 0) { throw "$name failed with exit code $LASTEXITCODE" }
}
& g++.exe --version
if ((& g++.exe -dumpmachine) -notmatch '^x86_64-w64-mingw32') { throw 'Expected x64 MinGW-w64' }
& windres.exe -Iout -I. src/ForTube.rc -O coff -o out/ForTube.res
Assert-BuildStep 'Resources'
$flags = @('-std=c++17','-Os','-Wall','-Wextra','-municode','-static','-ffunction-sections',
           '-fdata-sections','-finput-charset=UTF-8','-Iout','-s')
$libs = @('-Wl,--gc-sections,--nxcompat,--dynamicbase,--high-entropy-va,--no-insert-timestamp',
          '-lgdiplus','-lwinhttp','-lbcrypt','-lole32','-luuid','-lpdh','-lpsapi','-lwintrust','-lshell32','-ladvapi32','-luser32','-lgdi32')
& g++.exe @flags -mwindows src/main.cpp out/ForTube.res -o out/ForTube.exe @libs
Assert-BuildStep 'ForTube'
$hash = (Get-FileHash out/ForTube.exe -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$PSScriptRoot\out\SHA256SUMS.txt", "$hash  ForTube.exe" + [char]10, [Text.Encoding]::ASCII)
Get-Item out/ForTube.exe | Select-Object Name, Length
if ($Test) {
    & g++.exe '-std=c++17' -static -Wall -Wextra -Werror tests/model.cpp -o out/model.exe
    Assert-BuildStep 'Model build'
    & ./out/model.exe | Tee-Object -FilePath out/checks.txt
    Assert-BuildStep 'Model'
    & g++.exe @flags tests/windows.cpp -o out/check.exe @libs
    Assert-BuildStep 'Win32 test build'
    & ./out/check.exe | Tee-Object -FilePath out/checks.txt -Append
    Assert-BuildStep 'Win32 checks'
    if (!(Test-Path out/preview.png)) { throw 'Missing native preview' }
    $demo = Start-Process -FilePath ./out/ForTube.exe -ArgumentList '--demo' -PassThru
    try {
        Start-Sleep -Seconds 2
        $demo.Refresh()
        if ($demo.HasExited -or !$demo.Responding) { throw 'Demo did not start or stopped responding' }
        "ForTube demo working set: $([math]::Round($demo.WorkingSet64 / 1MB, 1)) MiB" | Tee-Object -FilePath out/checks.txt -Append
        if ($demo.MainWindowHandle -ne 0) {
            $null = $demo.CloseMainWindow()
            if (!$demo.WaitForExit(6000)) { throw 'Demo did not handle WM_CLOSE' }
        }
    } finally {
        if (!$demo.HasExited) { $demo.Kill() }
    }
}
