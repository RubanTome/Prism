# Updates an old Prism to the one just built, by clicking its button. Only for a
# computer that can be thrown away. Needs the installer from `npm run tauri build`.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This script changes the computer it runs on." }

function Confirm-That($what, $condition) {
    if (-not $condition) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}
function Confirm-Exit($what) { Confirm-That $what ($LASTEXITCODE -eq 0) }
function Get-Installed { (Get-Item $app).VersionInfo.ProductVersion }

$folder = "$env:ProgramFiles\Prism"
$app = "$folder\prism.exe"
$bundle = "target/release/bundle/nsis"
$version = (Get-Content package.json | ConvertFrom-Json).version
$new = "$bundle/Prism_${version}_x64-setup.exe"
$address = "http://127.0.0.1:8123"

# A key that only lives here: the real one never leaves the release workflow.
$key = "$env:RUNNER_TEMP\test.key"
npx tauri signer generate --ci --force --password test --write-keys $key | Out-Null
Confirm-Exit "a test key is created"

# The same Prism, but older, and looking for updates on this computer.
# Its window can be driven: WebView2 ignores the usual variable for administrators.
$config = "$env:RUNNER_TEMP\old.json"
$window = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json -AsHashtable).app.windows[0]
$window.additionalBrowserArgs = "--remote-debugging-port=9222"
@{
    version = "0.0.1"
    app = @{ windows = @($window) }
    plugins = @{ updater = @{
        pubkey = (Get-Content "$key.pub" -Raw).Trim()
        endpoints = @("$address/latest.json")
        dangerousInsecureTransportProtocol = $true
    } }
} | ConvertTo-Json -Depth 5 | Set-Content $config
npm run tauri build -- --config $config
Confirm-Exit "the old version is built"

npx tauri signer sign --private-key-path $key --password test --app-version $version $new
Confirm-Exit "the new version is signed"
node scripts/update-manifest.mjs $address
Confirm-Exit "the new version is announced"

Start-Process "$bundle/Prism_0.0.1_x64-setup.exe" -ArgumentList "/S" -Wait
Confirm-That "the old version is installed" ((Get-Installed) -eq "0.0.1")

$server = Start-Process python -ArgumentList "-m", "http.server", "8123", "--bind", "127.0.0.1", "--directory", $bundle -PassThru
try {
    # Someone changes the installer after it was signed.
    Copy-Item $new "$new.good"
    Add-Content $new "x"
    Start-Process $app
    # This computer runs it as an administrator, where a page cannot open files.
    node scripts/test-picture-click.mjs
    Confirm-Exit "a picture can be chosen"
    node scripts/test-update-click.mjs refused
    Confirm-Exit "a changed installer is refused"
    Confirm-That "nothing was installed" ((Get-Installed) -eq "0.0.1")

    Move-Item "$new.good" $new -Force
    node scripts/test-update-click.mjs accepted
    Confirm-Exit "the real one is accepted"
    foreach ($i in 1..120) {
        if ((Test-Path $app) -and (Get-Installed) -eq $version) { break }
        Start-Sleep -Milliseconds 500
    }
    Confirm-That "the new version is installed" ((Get-Installed) -eq $version)
    foreach ($i in 1..60) {
        $running = @(Get-Process prism -ErrorAction SilentlyContinue)
        if ($running.Count) { break }
        Start-Sleep -Milliseconds 500
    }
    Confirm-That "Prism started again by itself" ($running.Count -eq 1)
    Start-Sleep 10
    Confirm-That "it keeps running" (@(Get-Process prism -ErrorAction SilentlyContinue).Count -eq 1)
} finally {
    Stop-Process $server
}

Start-Process "$folder\uninstall.exe" -ArgumentList "/S" -Wait
foreach ($i in 1..60) { if (-not (Test-Path $folder)) { break }; Start-Sleep -Milliseconds 500 }
Confirm-That "nothing is left behind" (-not (Test-Path $folder))
