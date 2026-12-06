<#
Drive and capture the Windows app for tests and README screenshots, without touching your real list
and without simulated input (see Shot.cs).

    . .\tools\win-test.ps1                      # dot-source: defines the functions below
    $app = Start-RoostCopy -Json demo.json      # copies target\release\RepoRoost.exe + the list to a scratch folder
    Send-RoostCommand $app 103                  # ID_CHECK (Check for updates)
    Wait-RoostStatus $app 'Checked' 120         # wait until the status line says so
    Save-RoostShot $app shot.png                # PrintWindow capture (scale 1/1.6 for a 160% display)
    Stop-RoostCopy $app

Control ids (src/ui.rs): ID_CHECK 103, ID_SEEN 104, ID_SETTINGS 107, ID_EXPORT 109, ID_IMPORT 110,
ID_LIST 111, ID_STATUS 112, ID_FKIND 117, ID_FCLEAR 118, ID_STARS 120, ID_STOP 124.
#>

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not ('Shot' -as [type])) {
    Add-Type -ErrorAction Stop -Path (Join-Path $here 'Shot.cs') -ReferencedAssemblies System.Drawing
}
[Shot]::DpiAware()

$WM_COMMAND = 0x0111
$WM_CLOSE = 0x0010
$WM_KEYDOWN = 0x0100

function Start-RoostCopy {
    param(
        [Parameter(Mandatory)] [string] $Json,
        [string] $Exe = (Join-Path $here '..\target\release\RepoRoost.exe'),
        [string] $Folder = (Join-Path ([IO.Path]::GetTempPath()) ("roost-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8)))
    )
    New-Item -ItemType Directory -Force $Folder | Out-Null
    Copy-Item $Exe (Join-Path $Folder 'RepoRoost.exe')
    Copy-Item $Json (Join-Path $Folder 'projects.json')
    $p = Start-Process (Join-Path $Folder 'RepoRoost.exe') -PassThru
    $deadline = (Get-Date).AddSeconds(20)
    do {
        Start-Sleep -Milliseconds 300
        $h = [Shot]::MainWindow($p.Id)
    } while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline)
    if ($h -eq [IntPtr]::Zero) { throw 'RepoRoost did not open its window.' }
    [pscustomobject]@{ Process = $p; Hwnd = $h; Folder = $Folder }
}

function Send-RoostCommand($app, [int] $id) { [Shot]::Post($app.Hwnd, $WM_COMMAND, $id, 0) }

function Get-RoostStatus($app) { [Shot]::Text($app.Hwnd, 112) }

function Wait-RoostStatus($app, [string] $like, [int] $seconds = 60) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $s = Get-RoostStatus $app
        if ($s -like "*$like*") { return $s }
        Start-Sleep -Milliseconds 500
    }
    throw "Status did not reach '$like' in $seconds s; it says: $(Get-RoostStatus $app)"
}

function Save-RoostShot($app, [string] $path, [double] $scale = 1.0) {
    [Shot]::Capture($app.Hwnd, $app.Process.Id, (Resolve-Path -LiteralPath (Split-Path -Parent $path)).Path + '\' + (Split-Path -Leaf $path), $scale)
}

function Get-RoostDialogs($app) {
    foreach ($h in [Shot]::Windows($app.Process.Id, '')) {
        if ($h -ne $app.Hwnd) { [pscustomobject]@{ Hwnd = $h; Title = [Shot]::Text($h, 0); Texts = [Shot]::ChildTexts($h) } }
    }
}

$VK = @{ Down = 0x28; Up = 0x26; Right = 0x27; Left = 0x25; Enter = 0x0D; Esc = 0x1B; Home = 0x24 }

# Keys for an open popup menu or the focused control (posted to the app's thread: the menu loop reads them).
function Send-RoostKeys($app, [string[]] $keys) {
    foreach ($k in $keys) { [Shot]::Post($app.Hwnd, $WM_KEYDOWN, $VK[$k], 0); Start-Sleep -Milliseconds 150 }
}

function Get-RoostList($app) { [Shot]::Child($app.Hwnd, 111) }

# Right-click (or left-click) in the list at a client point: opens the row menu like a real click.
function Send-RoostListClick($app, [int] $x, [int] $y, [switch] $Right) {
    $list = Get-RoostList $app
    $lp = ($y -shl 16) -bor $x
    if ($Right) { [Shot]::Post($list, 0x0204, 2, $lp); [Shot]::Post($list, 0x0205, 0, $lp) }
    else { [Shot]::Post($list, 0x0201, 1, $lp); [Shot]::Post($list, 0x0202, 0, $lp) }
}

# Right-click a tab: WM_CONTEXTMENU with the screen point of client point (x, y) of the main window.
function Send-RoostTabMenu($app, [int] $x, [int] $y) {
    [Shot]::Post($app.Hwnd, 0x007B, [long]$app.Hwnd, [Shot]::ScreenPoint($app.Hwnd, $x, $y))
}

function Wait-RoostDialog($app, [string] $title, [int] $seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $d = Get-RoostDialogs $app | Where-Object { $_.Title -like "*$title*" } | Select-Object -First 1
        if ($d) { return $d }
        Start-Sleep -Milliseconds 300
    }
    throw "No window titled '$title' appeared."
}

function Get-RoostData($app) { Get-Content -Raw (Join-Path $app.Folder 'projects.json') | ConvertFrom-Json }

function Stop-RoostCopy($app, [switch] $Keep) {
    if (-not $app.Process.HasExited) {
        [Shot]::Post($app.Hwnd, $WM_CLOSE, 0, 0)
        if (-not $app.Process.WaitForExit(5000)) { $app.Process.Kill() }
    }
    if (-not $Keep) { Remove-Item -Recurse -Force $app.Folder -ErrorAction SilentlyContinue }
}
