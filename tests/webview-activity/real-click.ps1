# One mouse click on an HTML overlay's close button in four hosts, back to
# back (issue #2):
#   plain                 a WebView2 view in a plain top-level window;
#   adopted               the same view adopted into a plain Win32 window;
#   adopted-appcontainer  the same adopted, with its host in a package's
#                         AppContainer (low integrity, as andruna-app runs)
#                         and its parent in the test process (-Manual only);
#   owned-appcontainer    the host in a package's AppContainer, adopted into
#                         a plain top-level window that the contained
#                         process creates itself (spike S9 part A;
#                         -Manual only);
#   owned-appcontainer-dcomp
#                         the same with a top-level window styled like the
#                         task window (WS_EX_NOREDIRECTIONBITMAP and
#                         DirectComposition content; -Manual only);
#   task                  an app's WebView in a task window.
#
# Default: the tests make one real click each (SendInput), only when the
# variant's top-level window took the foreground and is the window under
# the button; otherwise that click is skipped.
#
# -Manual: no input from the tests at all. Each variant opens its window,
# the console asks the person at the PC to click the button, and the test
# waits up to 30 s for the page to report a click or a release, logs the
# events and moves on. At the end, one line per variant: whether the press
# and the click reached the page.
#
# usage (from the repository root; build first so the run is short):
#   cargo build -p andruna-app
#   cargo test -p andruna-webview --no-run
#   cargo test -p andruna-sysd --test webview_activity --no-run
#   powershell -ExecutionPolicy Bypass -File tests\webview-activity\real-click.ps1 [-Manual] [-TaskTree <dir>]
#
# -TaskTree: the checkout the task variant runs in (default: this one), for
# a checkout whose guest is staged and whose andruna-app is built when this
# one has none; the other variants need no guest.

param([switch]$Manual, [string]$TaskTree = "")

$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$env:ANDRUNA_DEBUG_POINTER = "1"
if ($Manual) {
    $env:ANDRUNA_TEST_MANUAL_CLICK = "1"
    Remove-Item Env:ANDRUNA_TEST_REAL_INPUT -ErrorAction SilentlyContinue
} else {
    $env:ANDRUNA_TEST_REAL_INPUT = "1"
}
$out = Join-Path (Get-Location) "out\real-click"
New-Item -ItemType Directory -Force $out | Out-Null

# The prompt shown to the person at the PC when a window waits for a click.
$prompt = "לחץ על כפתור ה-X בחלון שנפתח (עד 30 שניות)"
$names = @{
    "plain" = "חלון ביקורת רגיל";
    "adopted" = "חלון ביקורת מאומץ";
    "adopted-appcontainer" = "חלון ביקורת מאומץ, המארח ב-AppContainer";
    "owned-appcontainer" = "חלון רגיל של התהליך שב-AppContainer";
    "owned-appcontainer-dcomp" = "חלון DirectComposition של התהליך שב-AppContainer";
    "task" = "חלון האפליקציה"
}

# Runs a test, streaming its output to a log; shows the prompt when a
# variant waits for the click.
function Invoke-ClickTest([string]$log, [string[]]$cargoArgs) {
    & cargo @cargoArgs 2>&1 | ForEach-Object {
        $line = "$_"
        Add-Content -Path $log -Value $line -Encoding utf8
        if ($line -match "^manual: click now (\S+)") {
            Write-Host ""
            Write-Host ("== " + $names[$Matches[1]] + ": " + $prompt) -ForegroundColor Yellow
        }
    }
    return $LASTEXITCODE
}

$control = "$out\control.log"
$contained = "$out\contained.log"
$task = "$out\task.log"
Remove-Item $control, $contained, $task -ErrorAction SilentlyContinue
$c1 = Invoke-ClickTest $control @("test", "-p", "andruna-webview", "--test", "click_control", "--", "--nocapture")
$c2 = 0
if ($Manual) {
    # adopted-appcontainer, owned-appcontainer-dcomp and owned-appcontainer,
    # one after the other.
    $c2 = Invoke-ClickTest $contained @("test", "-p", "andruna-webview", "--test", "appcontainer", "a_click_reaches", "--", "--nocapture", "--test-threads=1")
}
if ($TaskTree) { Push-Location $TaskTree }
$c3 = Invoke-ClickTest $task @("test", "-p", "andruna-sysd", "--test", "webview_activity", "an_html_button", "--", "--nocapture")
if ($TaskTree) { Pop-Location }

Remove-Item Env:ANDRUNA_TEST_REAL_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:ANDRUNA_TEST_MANUAL_CLICK -ErrorAction SilentlyContinue
Write-Host ""
$logs = @($control, $task)
if ($Manual) { $logs = @($control, $contained, $task) }
if ($Manual) {
    Select-String $logs -Pattern "^manual(-result)? " | ForEach-Object { $_.Line }
} else {
    Select-String $control -Pattern "^control |panicked" | ForEach-Object { $_.Line }
    Select-String $task -Pattern "click:|skipped|panicked" | ForEach-Object { $_.Line }
}
"exit codes: control $c1, contained $c2, task window $c3; logs in $out"
