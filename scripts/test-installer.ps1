# Installs, sets up, starts and removes Prism. Only for a computer that can be
# thrown away, such as a CI runner: it also installs the PawnIO driver.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This script changes the computer it runs on." }

function Confirm-That($what, $condition) {
    if (-not $condition) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}
function Invoke-Program($file, $arguments) {
    $process = Start-Process $file -ArgumentList $arguments -PassThru
    if (-not $process.WaitForExit(120000)) { $process.Kill(); throw "$file $arguments did not end" }
    $process.ExitCode
}
function Wait-Prism($count) {
    # Two of them may overlap for a moment.
    foreach ($i in 1..40) {
        $running = @(Get-Process prism -ErrorAction SilentlyContinue)
        if ($running.Count -eq $count) { return $running }
        Start-Sleep -Milliseconds 500
    }
    throw "FAILED: $($running.Count) Prism running instead of $count"
}

$setup = (Get-ChildItem target/release/bundle/nsis/*-setup.exe | Select-Object -First 1).FullName
$folder = "$env:ProgramFiles\Prism"
$app = "$folder\prism.exe"
$driver = "$env:ProgramFiles\PawnIO\PawnIOLib.dll"
$old = "$env:LOCALAPPDATA\Prism"

# The last version that installed itself for one user
$oldSetup = "$env:RUNNER_TEMP\old-setup.exe"
Invoke-WebRequest https://github.com/RubanTome/Prism/releases/download/v0.4.0/Prism_0.4.0_x64-setup.exe -OutFile $oldSetup
Confirm-That "the old version installs" ((Invoke-Program $oldSetup "/S") -eq 0)
Confirm-That "the old version is there" (Test-Path "$old\prism.exe")

Confirm-That "the new version installs" ((Invoke-Program $setup "/S") -eq 0)
Confirm-That "it is in Program Files" (Test-Path $app)
Confirm-That "the old version is gone" (-not (Test-Path $old))
$entries = "Software\Microsoft\Windows\CurrentVersion\Uninstall\Prism"
Confirm-That "it is listed once" ((Test-Path "HKLM:\$entries") -and -not (Test-Path "HKCU:\$entries"))
Confirm-That "this computer is not concerned" ((Invoke-Program $app "--memory-status") -eq 0)
Confirm-That "so no driver was installed" (-not (Test-Path $driver))

Confirm-That "the memory setup works" ((Invoke-Program $app "--setup-memory") -eq 0)
Confirm-That "the driver is installed" (Test-Path $driver)
Confirm-That "it can be repeated" ((Invoke-Program $app "--setup-memory") -eq 0)
$task = Get-ScheduledTask Prism
Confirm-That "the task has administrator rights" ($task.Principal.RunLevel -eq "Highest")
Confirm-That "the task starts Prism" ($task.Actions[0].Execute.Trim('"') -eq $app)
Confirm-That "no file is left behind" (-not (Test-Path "$folder\task.xml"))

# As when Windows starts: in the tray, without the browser of the window.
$startup = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
# A new Windows does not have it yet.
if (-not (Test-Path $startup)) { New-Item $startup | Out-Null }
Set-ItemProperty $startup Prism "`"$app`" --background"
function Get-Pages($id) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$id AND Name='msedgewebview2.exe'") }
schtasks /run /tn PrismBackground
$first = (Wait-Prism 1)[0].Id
Start-Sleep 20
Confirm-That "it starts without a window" ((Get-Pages $first).Count -eq 0)
$used = [math]::Round((Get-Process -Id $first).PrivateMemorySize64 / 1MB, 1)
Write-Host "private memory in the background: $used MB"
Invoke-Program $app "--background" | Out-Null
Start-Sleep 5
Confirm-That "a second start with Windows shows nothing" ((Get-Pages $first).Count -eq 0)
schtasks /run /tn Prism
Start-Sleep 10
Confirm-That "opening Prism shows the window" ((Get-Pages $first).Count -gt 0)
schtasks /run /tn Prism
Start-Sleep 5
Confirm-That "a second start keeps the first Prism" ((Wait-Prism 1)[0].Id -eq $first)

# The uninstaller copies itself elsewhere, and the copy goes on after it.
Invoke-Program "$folder\uninstall.exe" "/S" | Out-Null
# Windows gives Prism 30 seconds to close, and its first start on a new computer can be busy.
foreach ($i in 1..120) { if (-not (Test-Path $folder)) { break }; Start-Sleep -Milliseconds 500 }
if (Test-Path $folder) {
    Get-ChildItem $folder | Format-Table Name, Length | Out-String | Write-Host
    Get-Process | Where-Object { $_.Name -match "prism|^Un_|uninstall" } | Format-Table Name, Id, StartTime | Out-String | Write-Host
}
Confirm-That "Prism is removed" (-not (Test-Path $folder))
Confirm-That "the tasks are removed" (-not (Get-ScheduledTask Prism, PrismBackground -ErrorAction SilentlyContinue))
Confirm-That "nothing starts with Windows any more" (-not (Get-ItemProperty $startup Prism -ErrorAction SilentlyContinue))
Confirm-That "the driver stays for other programs" (Test-Path $driver)
