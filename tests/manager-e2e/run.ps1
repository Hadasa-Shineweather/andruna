# The manager end to end against a private sysd (tests/manager-e2e/README.md).
#
# Stages an install-like runtime (the manager's Debug build beside
# andruna-sysd.exe and andruna-launch.exe), starts the manager with a
# development instance and data root, and drives it through UI Automation:
# controls are invoked, selected and scrolled through their automation
# patterns, no mouse or keyboard input is injected. Screenshots come from
# the manager itself (ANDRUNA_MANAGER_SNAPSHOT_DIR, Debug builds).
#
# Steps: the install dialog installs tests/reset-app/reset.apk; the library
# shows it; its page opens from the tile; Clear cache and Clear data (with
# files the script puts in the app's data directory) delete what they
# should; a window size preset is written; Uninstall removes the app, its
# data, its shortcut and its window choice. With -Launch (needs the guest:
# cargo xtask stage-dev), Open starts the app and the uninstall happens
# while it runs. Any failed check ends the script with an error.
#
# Run with Windows PowerShell (UI Automation is part of its .NET):
#   powershell -NoProfile -ExecutionPolicy Bypass -File tests/manager-e2e/run.ps1 [-Launch]

param(
    # andruna-sysd.exe, andruna-launch.exe (and with -Launch andruna-app.exe,
    # andruna-elf.exe).
    [string]$BinDir = '',
    # The manager's Debug build output.
    [string]$ManagerDir = '',
    [string]$Out = '',
    [string]$Instance = 'manager-e2e',
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $BinDir) {
    $BinDir = @('target\x86_64-pc-windows-gnullvm\release', 'target\release') |
        ForEach-Object { Join-Path $Repo $_ } |
        Where-Object { Test-Path (Join-Path $_ 'andruna-sysd.exe') } | Select-Object -First 1
    if (-not $BinDir) { throw 'no andruna-sysd.exe: build it (cargo xtask build --release) or pass -BinDir' }
}
if (-not $ManagerDir) {
    $ManagerDir = Join-Path $Repo 'ui\src\Andruna.Manager\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64'
}
if (-not (Test-Path (Join-Path $ManagerDir 'Andruna.Manager.exe'))) {
    throw "no Debug manager in $ManagerDir (dotnet build ui/src/Andruna.Manager -r win-x64)"
}
if (-not $Out) { $Out = Join-Path $Repo 'out\manager-e2e' }
$Runtime = Join-Path $Out 'runtime'
$Root = Join-Path $Out 'root'
$Shots = Join-Path $Out 'shots'
$Apk = Join-Path $Repo 'tests\reset-app\reset.apk'
$Package = 'org.andruna.reset'
$Label = 'Reset'

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$CT = [System.Windows.Automation.ControlType]

function Step([string]$s) { Write-Host "== $s" }
function Check([bool]$ok, [string]$what) {
    if (-not $ok) { throw "check failed: $what" }
    Write-Host "   ok: $what"
}
function Cond($prop, $value) { New-Object System.Windows.Automation.PropertyCondition($prop, $value) }
function Wait-Until([scriptblock]$probe, [string]$what, [int]$timeoutS = 30) {
    $until = (Get-Date).AddSeconds($timeoutS)
    while ((Get-Date) -lt $until) {
        $r = & $probe
        if ($r) { return $r }
        Start-Sleep -Milliseconds 200
    }
    throw "timed out: $what"
}
function Find-Named($root, [string]$name, $type = $null, [int]$timeoutS = 30) {
    $c = Cond $A::NameProperty $name
    if ($type) { $c = New-Object System.Windows.Automation.AndCondition($c, (Cond $A::ControlTypeProperty $type)) }
    Wait-Until { $e = $root.FindFirst($TS::Descendants, $c); if ($e -and $e.Current.IsEnabled) { $e } } "'$name'" $timeoutS
}
function Find-Id($root, [string]$id, [int]$timeoutS = 30) {
    Wait-Until { $e = $root.FindFirst($TS::Descendants, (Cond $A::AutomationIdProperty $id)); if ($e -and $e.Current.IsEnabled) { $e } } "id $id" $timeoutS
}
function Invoke-El($e) {
    $p = $null
    if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); return }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $p.Select(); return }
    throw "cannot invoke '$($e.Current.Name)'"
}
function Texts($root) {
    $root.FindAll($TS::Descendants, (Cond $A::ControlTypeProperty $CT::Text)) | ForEach-Object { $_.Current.Name }
}
# The bidi controls (marks U+200E and U+200F, isolates U+2066..U+2069) that
# keep names and numbers in their own direction. Built from code points: the
# script is read as ANSI by Windows PowerShell, so it stays ASCII.
$Bidi = "[$([char]0x200E)$([char]0x200F)$([char]0x2066)-$([char]0x2069)]"
function Wait-Text($root, [string]$pattern, [int]$timeoutS = 30) {
    # Matched without the bidi controls.
    try {
        Wait-Until { Texts $root | Where-Object { ($_ -replace $Bidi, '') -match $pattern } | Select-Object -First 1 } "text /$pattern/" $timeoutS
    } catch {
        # What was shown instead, with the code points of non-ASCII characters, for the log.
        Write-Host 'texts shown:'
        Texts $root | ForEach-Object {
            $shown = -join ($_.ToCharArray() | ForEach-Object { if ([int]$_ -gt 126) { '<U+{0:X4}>' -f [int]$_ } else { $_ } })
            Write-Host "  $shown"
        }
        throw
    }
}
function Scroll($root, [double]$percent) {
    $sv = $root.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object {
        $p = $null; $_.TryGetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern, [ref]$p) -and $p.Current.VerticallyScrollable
    } | Select-Object -Last 1
    if ($sv) {
        $sv.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern).SetScrollPercent(-1, $percent)
        Start-Sleep -Milliseconds 500
    }
}
function Snap([string]$name) {
    $png = Join-Path $Shots "$name.png"
    Remove-Item $png -ErrorAction SilentlyContinue
    Set-Content -Path (Join-Path $Shots "$name.request") -Value ''
    Wait-Until { (Test-Path $png) -and -not (Test-Path (Join-Path $Shots "$name.request")) } "snapshot $name" 30 | Out-Null
}
function Sysd-Log { Get-Content (Join-Path $Root 'logs\sysd.log') -ErrorAction SilentlyContinue }
function Start-Manager([string[]]$arguments) {
    $env:ANDRUNA_MANAGER_INSTANCE = $Instance
    $env:ANDRUNA_MANAGER_ROOT = $Root
    $env:ANDRUNA_MANAGER_SETTINGS = Join-Path $Out 'manager.json'
    $env:ANDRUNA_MANAGER_SNAPSHOT_DIR = $Shots
    Start-Process -FilePath (Join-Path $Runtime 'Andruna.Manager.exe') -ArgumentList $arguments -PassThru
}
function Stop-Ours {
    Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($Runtime, 'OrdinalIgnoreCase') } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
function Copy-Tree([string]$from, [string]$to) {
    New-Item -ItemType Directory -Force $to | Out-Null
    Copy-Item -Path (Join-Path $from '*') -Destination $to -Recurse -Force
}

Step 'stage'
Stop-Ours
Remove-Item -Recurse -Force $Root, $Shots -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Runtime, $Root, $Shots | Out-Null
Copy-Tree $ManagerDir $Runtime
$exes = @('andruna-sysd.exe', 'andruna-launch.exe')
if ($Launch) { $exes += @('andruna-app.exe', 'andruna-elf.exe') }
foreach ($f in $exes) { Copy-Item (Join-Path $BinDir $f) $Runtime -Force }
if ($Launch) {
    # The guest where an install has it (xtask app-sweep's staging).
    $guest = Join-Path $Repo 'out\guest\x64'
    Copy-Tree (Join-Path $guest 'art-root') (Join-Path $Runtime 'art')
    Copy-Tree (Join-Path $guest 'system-root') (Join-Path $Runtime 'system')
    foreach ($f in 'libhwui.so', 'libandruna_overlay.so', 'libandruna_view.so', 'libandroid.so', 'libgui.so',
                   'libui.so', 'libnativewindow.so', 'libnativedisplay.so') {
        $p = Join-Path $guest "hwui\out\$f"
        if (Test-Path $p) { Copy-Item $p (Join-Path $Runtime 'system\lib64') -Force }
    }
    New-Item -ItemType Directory -Force (Join-Path $Runtime 'gles'), (Join-Path $Runtime 'angle') | Out-Null
    Copy-Item (Join-Path $Repo 'out\gles\x64\guest\*.so') (Join-Path $Runtime 'gles') -Force
    Copy-Item (Join-Path $Repo 'out\angle\x64\bin\*.dll') (Join-Path $Runtime 'angle') -Force
    # The installer's step (a GUI program: Start-Process waits for it).
    $prep = Start-Process -FilePath (Join-Path $Runtime 'andruna-sysd.exe') -ArgumentList @('--prepare-runtime', '--root', "`"$Root`"") -Wait -PassThru
    if ($prep.ExitCode -ne 0) { throw "andruna-sysd --prepare-runtime failed ($($prep.ExitCode))" }
}
Set-Content -Path (Join-Path $Out 'manager.json') -Value '{ "language": "english", "theme": "light" }'
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) "$Label.lnk"
$hadUserShortcut = Test-Path $startMenu

try {
    Step 'install dialog'
    $p = Start-Manager @('--install', "`"$Apk`"")
    $w = Wait-Until { $A::RootElement.FindFirst($TS::Children, (Cond $A::ProcessIdProperty $p.Id)) } 'the manager window' 60
    $install = Find-Named $w 'Install' $CT::Button 120
    Wait-Text $w "^$Label$" | Out-Null
    Snap '01-install-dialog'
    $sysd = Get-CimInstance Win32_Process -Filter "Name='andruna-sysd.exe'" | Where-Object { $_.ExecutablePath.StartsWith($Runtime, 'OrdinalIgnoreCase') }
    Check ($sysd -and $sysd.CommandLine -match "--instance $Instance" -and $sysd.CommandLine -match [regex]::Escape($Root)) 'the manager started the private sysd'
    Invoke-El $install
    Find-Id $w 'CloseButton' 300 | Out-Null
    Find-Named $w 'Open' $CT::Button 300 | Out-Null
    Wait-Text $w 'is installed' | Out-Null
    Snap '02-installed'
    Check (Test-Path (Join-Path $Root "start-menu\$Label.lnk")) 'the shortcut is in the private root'
    Check ((Test-Path $startMenu) -eq $hadUserShortcut) "the user's Start menu is untouched"
    Invoke-El (Find-Id $w 'CloseButton')

    Step 'library'
    $tile = Find-Named $w $Label $CT::ListItem
    Check ($null -ne (Find-Named $w 'Install APK' $CT::Button)) 'the Install APK button has a name'
    Snap '03-library'
    Invoke-El $tile
    Wait-Text $w ([regex]::Escape($Package)) | Out-Null
    Snap '04-app-page'

    Step 'clear cache and data'
    $app = Join-Path $Root "data\$Package\data\user\0\$Package"
    New-Item -ItemType Directory -Force (Join-Path $app 'cache'), (Join-Path $app 'files') | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $app 'cache\thumbs.bin'), (New-Object byte[] 4000))
    [IO.File]::WriteAllBytes((Join-Path $app 'files\notes.db'), (New-Object byte[] 2000))
    # A second start hands --app to this manager, which shows the page again.
    (Start-Manager @('--app', $Package)).WaitForExit(30000) | Out-Null
    Wait-Text $w '^6([.,]0)? KB$' | Out-Null
    Scroll $w 55
    Invoke-El (Find-Named $w 'Clear cache' $CT::Button)
    Wait-Text $w '^4([.,]0)? KB of temporary files' | Out-Null
    Check (-not (Test-Path (Join-Path $app 'cache\thumbs.bin')) -and (Test-Path (Join-Path $app 'files\notes.db'))) 'Clear cache deleted the cache only'
    Snap '05-cache-cleared'
    Scroll $w 55
    Invoke-El (Find-Named $w 'Clear data' $CT::Button)
    Invoke-El (Find-Id $w 'PrimaryButton')
    Wait-Text $w 'was deleted' | Out-Null
    Check (@(Get-ChildItem -Force (Join-Path $Root "data\$Package")).Count -eq 0) 'Clear data emptied the data directory'
    Snap '06-data-cleared'

    Step 'window size'
    Scroll $w 75
    $combo = Find-Named $w 'Window size' $CT::ComboBox
    $ec = $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $ec.Expand()
    (Find-Named $A::RootElement 'Tablet, landscape' $null 10).GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    try { $ec.Collapse() } catch { }
    $settings = Join-Path $Root 'system\window-settings.txt'
    Wait-Until { (Get-Content $settings -ErrorAction SilentlyContinue) -contains "app.$Package=tablet_landscape" } 'the preset in window-settings.txt' | Out-Null
    Check $true 'the preset is written'
    Snap '07-window-preset'

    if ($Launch) {
        Step 'open'
        Scroll $w 0
        $n = @(Sysd-Log).Count
        Invoke-El (Find-Named $w 'Open' $CT::Button)
        Wait-Until { Sysd-Log | Select-Object -Skip $n | Where-Object { $_ -match "event=activity_resumed package=$Package" } } 'the app resumed' 180 | Out-Null
        Check $true 'Open started the app'
    }

    Step 'uninstall'
    Scroll $w 100
    $n = @(Sysd-Log).Count
    Invoke-El (Find-Named $w 'Uninstall' $CT::Button)
    Invoke-El (Find-Id $w 'PrimaryButton')
    Wait-Text $w 'was removed from this PC' 60 | Out-Null
    Snap '08-uninstalled'
    $log = Sysd-Log | Select-Object -Skip $n
    Check (@($log | Where-Object { $_ -match "event=uninstalled package=$Package" }).Count -eq 1) 'sysd uninstalled it'
    if ($Launch) {
        Check (@($log | Where-Object { $_ -match "event=host_exited package=$Package .*stopped=true" }).Count -ge 1) 'the running app was stopped first'
        $reset = Wait-Until { Sysd-Log | Select-Object -Skip $n | Where-Object { $_ -match "event=package_reset package=$Package " } | Select-Object -First 1 } 'package_reset in sysd.log'
        Check ($reset -match 'alarms=1' -and $reset -match 'jobs=1' -and $reset -match 'shortcuts=1' -and $reset -match 'notifications=1') 'the system server dropped what the app left'
    }
    Check (-not (Test-Path (Join-Path $Root "start-menu\$Label.lnk"))) 'the shortcut is gone'
    Check (-not (Test-Path (Join-Path $Root "data\$Package"))) 'the data is gone'
    Check (-not ((Get-Content $settings -ErrorAction SilentlyContinue) -match [regex]::Escape("app.$Package="))) 'the window choice is gone'
    Invoke-El (Find-Id $w 'LibraryItem')
    Wait-Text $w '^No apps yet$' | Out-Null
    Snap '09-library-empty'
    Write-Host "manager end to end: passed; screenshots in $Shots"
} catch {
    Write-Host "manager end to end: FAILED: $_"
    Write-Host '--- sysd.log (last 40 lines)'
    Sysd-Log | Select-Object -Last 40 | ForEach-Object { Write-Host $_ }
    throw
} finally {
    Stop-Ours
}
