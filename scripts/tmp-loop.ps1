$setup = (Get-ChildItem target/release/bundle/nsis/*-setup.exe | Select-Object -First 1).FullName
$old = "$env:RUNNER_TEMP\v6.exe"
Invoke-WebRequest https://github.com/RubanTome/Prism/releases/download/v0.6.0/Prism_0.6.0_x64-setup.exe -OutFile $old
$folder = "$env:ProgramFiles\Prism"
foreach ($round in 1..5) { foreach ($s in $old, $setup) {
    Start-Process $s -ArgumentList "/S" -Wait
    Start-Process "$folder\prism.exe"; Start-Sleep 8
    $watch = [Diagnostics.Stopwatch]::StartNew()
    Start-Process "$folder\uninstall.exe" -ArgumentList "/S" -Wait
    $gone = $null
    while ($watch.Elapsed.TotalSeconds -lt 45 -and (Test-Path $folder)) {
        if (-not $gone -and -not (Get-Process prism -ErrorAction SilentlyContinue)) { $gone = $watch.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 50
    }
    $left = (Get-ChildItem $folder -ErrorAction SilentlyContinue).Name -join ","
    $procs = (Get-Process | Where-Object { $_.Name -match "prism|^Un_" } | ForEach-Object { "$($_.Name):$($_.Id)" }) -join ","
    Write-Host "LOOP $(Split-Path $s -Leaf) folder gone $($watch.Elapsed.TotalSeconds) process gone $gone left [$left] procs [$procs]"
    Get-Process prism -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 1; Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
} }
