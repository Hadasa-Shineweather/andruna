# One mouse click on an HTML overlay's close button in three hosts, back to
# back (issue #2): a WebView2 view in a plain top-level window, the same
# view adopted into a plain Win32 window, and an app's WebView in a task
# window.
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
#   cargo test -p andruna-webview --test click_control --no-run
#   cargo test -p andruna-sysd --test webview_activity --no-run
#   powershell -ExecutionPolicy Bypass -File tests\webview-activity\real-click.ps1 [-Manual]

param([switch]$Manual)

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
$names = @{ "plain" = "חלון ביקורת רגיל"; "adopted" = "חלון ביקורת מאומץ"; "task" = "חלון האפליקציה" }

# Runs a test, streaming its output to a log; shows the prompt when a
# variant waits for the click.
function Invoke-ClickTest([string]$log, [string[]]$cargoArgs) {
    & cargo @cargoArgs 2>&1 | ForEach-Object {
        $line = "$_"
        Add-Content -Path $log -Value $line -Encoding utf8
        if ($line -match "^manual: click now (\w+)") {
            Write-Host ""
            Write-Host ("== " + $names[$Matches[1]] + ": " + $prompt) -ForegroundColor Yellow
        }
    }
    return $LASTEXITCODE
}

Remove-Item "$out\control.log", "$out\task.log" -ErrorAction SilentlyContinue
$control = Invoke-ClickTest "$out\control.log" @("test", "-p", "andruna-webview", "--test", "click_control", "--", "--nocapture")
$task = Invoke-ClickTest "$out\task.log" @("test", "-p", "andruna-sysd", "--test", "webview_activity", "an_html_button", "--", "--nocapture")

Remove-Item Env:ANDRUNA_TEST_REAL_INPUT -ErrorAction SilentlyContinue
Remove-Item Env:ANDRUNA_TEST_MANUAL_CLICK -ErrorAction SilentlyContinue
Write-Host ""
if ($Manual) {
    Select-String "$out\control.log", "$out\task.log" -Pattern "^manual(-result)? " | ForEach-Object { $_.Line }
} else {
    Select-String "$out\control.log" -Pattern "^control |panicked" | ForEach-Object { $_.Line }
    Select-String "$out\task.log" -Pattern "click:|skipped|panicked" | ForEach-Object { $_.Line }
}
"control: exit $control; task window: exit $task; logs in $out"
