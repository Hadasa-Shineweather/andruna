# One real mouse click on an HTML overlay's close button in three hosts,
# back to back (issue #2): a WebView2 view in a plain top-level window, the
# same view adopted into a plain Win32 window, and an app's WebView in a
# task window. Each click is made only when the variant's top-level window
# took the foreground and is the window under the button; otherwise that
# click is skipped. Run on a clear, unlocked desktop; do not touch the mouse
# while it runs.
#
# usage (from the repository root):
#   powershell -ExecutionPolicy Bypass -File tests\webview-activity\real-click.ps1
# Build first (cargo test --no-run for both tests) so the run itself is short.

$ErrorActionPreference = "Continue"
$env:ANDRUNA_TEST_REAL_INPUT = "1"
$env:ANDRUNA_DEBUG_POINTER = "1"
$out = Join-Path (Get-Location) "out\real-click"
New-Item -ItemType Directory -Force $out | Out-Null

cargo test -p andruna-webview --test click_control -- --nocapture *> "$out\control.log"
$control = $LASTEXITCODE
cargo test -p andruna-sysd --test webview_activity an_html_button -- --nocapture *> "$out\task.log"
$task = $LASTEXITCODE

Remove-Item Env:ANDRUNA_TEST_REAL_INPUT
Select-String "$out\control.log" -Pattern "^control |panicked" | ForEach-Object { $_.Line }
Select-String "$out\task.log" -Pattern "click:|skipped|panicked" | ForEach-Object { $_.Line }
"control: exit $control; task window: exit $task; logs in $out"
