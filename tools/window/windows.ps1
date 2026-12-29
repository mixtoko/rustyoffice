# Opens the real window of RustyOffice on a Windows runner and uses it as a person would: types with
# the keyboard of the system, saves, copies and pastes with Notepad, resizes, changes the scale of
# the screen, prints and closes; then looks at what was left in the files. Nothing is installed.
# Every step is tried even if another failed; the failures are listed at the end.
# ONLY FOR A MACHINE THAT IS THROWN AWAY. Without asking, it
#   - closes by force every RustyOffice, Notepad and "Open with" there is, with what they have
#     unsaved, and the first questions of Windows;
#   - minimises whatever other window comes in front;
#   - deletes the settings and the recovery copies of RustyOffice;
#   - changes the clipboard, the keyboard layout, and the size and the scale of the screen;
#   - adds a printer, "Window test", and leaves it as the default one;
#   - moves the mouse and types.
# So it only starts on GitHub Actions, or with -ThisMachineIsDisposable.
# Usage: pwsh tools/window/windows.ps1 -Exe rustyoffice.exe -Samples DIR -Out DIR [-Only text] [-ThisMachineIsDisposable]
#   Out gets a screenshot of each step. Only: just the steps whose name has that text.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Samples, [Parameter(Mandatory)][string]$Out, [string]$Only = '', [switch]$ThisMachineIsDisposable)
if ($env:GITHUB_ACTIONS -ne 'true' -and -not $ThisMachineIsDisposable) {
    [Console]::Error.WriteLine('This closes programs without saving, deletes the settings of RustyOffice and changes those of the machine (see the top of the script). Nothing was done. On a machine that does not matter: -ThisMachineIsDisposable')
    exit 2
}
Set-StrictMode -Version 1
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$Samples = (Resolve-Path $Samples).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -Path (Join-Path $PSScriptRoot 'windows.cs')
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
# With a space and an accent, as the folders of people have.
$Work = Join-Path ([IO.Path]::GetTempPath()) "window tést $PID"
New-Item -ItemType Directory -Force $Work | Out-Null
$failures = [Collections.Generic.List[string]]::new()
$shots = 0
$VK = @{ Ctrl = 0x11; Shift = 0x10; Alt = 0x12; Win = 0x5B; Enter = 0x0D; Esc = 0x1B; Tab = 9; Home = 0x24; End = 0x23; Left = 0x25; Up = 0x26; Right = 0x27; Down = 0x28; Delete = 0x2E; F2 = 0x71; F4 = 0x73 }

[Native]::Ours = @([IO.Path]::GetFileNameWithoutExtension($Exe), 'notepad')
# The first questions of Windows, and what this opens.
function Tidy([string[]]$also = @()) {
    Get-Process (@('WWAHost', 'OpenWith') + $also) -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "  closed: $($_.ProcessName)"
        $_ | Stop-Process -Force -ErrorAction SilentlyContinue
    }
}
# Our windows and processes, whatever their state; nor does the next one offer to recover it.
function Stop-Ours {
    if (-not @(Ours).Count) { return }
    Ours | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    foreach ($d in $env:APPDATA, $env:LOCALAPPDATA) { Remove-Item -Recurse -Force (Join-Path $d 'rustyoffice') -ErrorAction SilentlyContinue }
}
# Before opening something, away with what came in front by itself: what was not there at the start.
$script:base = @()
function Clear-Front {
    foreach ($n in 1..5) {
        $f = [Native]::GetForegroundWindow()
        if ($f -in $script:base -or [Native]::OursInFront() -or [Native]::Front() -eq 'nobody') { return }
        Write-Host "  moved aside before opening ($n of 5): $([Native]::Front())"
        if ([Native]::Minimises($f)) { [Native]::ShowWindow($f, 6) | Out-Null }
        else { foreach ($w in $script:base) { if ([Native]::ClickTitle($w)) { break } } }
        Start-Sleep -Milliseconds 500
    }
}
# Opens something and says how its window came: 'front' by itself; 'taken' if another program put
# itself in front meanwhile, which says nothing of ours; or 'behind', which is a fault of ours.
function Open-Watched([string[]]$a, [string]$title) {
    Clear-Front
    $was = [Native]::GetForegroundWindow()
    [Native]::Watch()
    try {
        # Start-Process joins the arguments as they come.
        $q = @($a | ForEach-Object { "`"$_`"" })
        if ($q.Count) { Start-Process -FilePath $Exe -ArgumentList $q } else { Start-Process -FilePath $Exe }
        $w = Get-Window $title
        Wait { [Native]::GetForegroundWindow() -eq $w.Handle } 5 | Out-Null
    } finally { $seen = @([Native]::Seen()) }
    $others = @($seen | Where-Object { $_.Handle -ne $was -and -not $_.Ours -and -not $_.Nobody })
    $how = if ($seen | Where-Object Handle -eq $w.Handle) { 'front' } elseif ($others.Count) { 'taken' } else { 'behind' }
    @{ Window = $w; How = $how; Who = ($seen.Name -join ', ') }
}
function Capture {
    $size = [Native]::Screen(0, 0) -split 'x'
    $b = [Drawing.Bitmap]::new([int]$size[0], [int]$size[1])
    $g = [Drawing.Graphics]::FromImage($b)
    try { $g.CopyFromScreen(0, 0, 0, 0, $b.Size) } catch { Write-Host "  no screenshot: $_" }
    $g.Dispose()
    $b
}
function Shot([string]$name) {
    $script:shots++
    $b = Capture
    $b.Save((Join-Path $Out ('{0:d2}-{1}.png' -f $script:shots, ($name -replace '[^\w-]+', '-'))))
    $b
}
function Check([bool]$ok, [string]$what) {
    if ($ok) { Write-Host "  ok $what" } else {
        Write-Host "::error::$($script:step): $what"
        $failures.Add("$($script:step): $what")
        (Shot "FAILED $($script:step)").Dispose()
    }
}
function Wait([scriptblock]$what, [double]$seconds = 20) {
    $end = (Get-Date).AddSeconds($seconds)
    do {
        $r = & $what
        if ($r) { return $r }
        Start-Sleep -Milliseconds 100
    } while ((Get-Date) -lt $end)
    $null
}
# Gives the front to a window, as a click on the taskbar.
function Bring($handle) {
    [Native]::Last = $handle
    [Native]::SetForegroundWindow($handle) | Out-Null
    Wait { [Native]::GetForegroundWindow() -eq $handle } 2 | Out-Null
}
function Press([string[]]$keys) {
    [Native]::Chord([uint16[]]($keys | ForEach-Object { if ($VK.ContainsKey($_)) { $VK[$_] } else { [int][char]$_.ToUpper() } }))
    Start-Sleep -Milliseconds 120
}
function Ours { @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($Exe)) -ErrorAction SilentlyContinue) }
function Windows([string]$title = '*') {
    $ids = [uint32[]]@(Ours | ForEach-Object Id)
    if ($ids.Count -eq 0) { return @() }
    @([Native]::Windows($ids) | Where-Object { $_.Title -like $title -and $_.Title -ne '' })
}
function Get-Window([string]$title, [double]$seconds = 30) {
    $w = Wait { Windows $title | Select-Object -First 1 } $seconds
    if (-not $w) { throw "no window '$title'; there are: $((Windows | ForEach-Object Title) -join ' | ')" }
    $w
}
# Processor used so far, in ms.
function Used { (Ours | Measure-Object -Sum { $_.TotalProcessorTime.TotalMilliseconds }).Sum }
# Colours: from how many on there is a document to see, and not only the bars.
function Start-Office([string[]]$a, [string]$title, [int]$colours = 60) {
    foreach ($n in 1..3) {
        $o = Open-Watched $a $title
        if ($o.How -ne 'taken') { break }
        Write-Host "::warning::$($script:step): another program put itself in front while ours opened ($n of 3): $($o.Who)"
        if ($n -eq 3) { throw "TAKEN: in front, $($o.Who)" }
        Stop-Ours
    }
    $w = $o.Window
    Check ($o.How -eq 'front') "it comes to the front by itself: $($o.Who)"
    [Native]::Last = $w.Handle
    [Native]::Guard()
    # The document is read in another thread, and the first time Windows looks at everything. Twice
    # the same, as a window that is still fading in shows what is behind it.
    $t = Get-Date
    $script:look = -1
    $drawn = Wait {
        # What covers ours has colours too, and would be taken for the document.
        [Native]::Guard()
        $n = (Look (Capture) $w).Colours
        $same = $n -gt $colours -and $n -eq $script:look
        $script:look = $n
        $same
        Start-Sleep -Milliseconds 200
    } 30
    Check ([bool]$drawn) ('the document is seen, {0:n1} s after its window' -f ((Get-Date) - $t).TotalSeconds)
    # And the dictionaries: until it has had nothing to do for a while.
    $script:before = -1000.0; $script:quiet = 0
    $still = Wait {
        Start-Sleep -Milliseconds 400
        $now = Used
        if ($now - $script:before -lt 5) { $script:quiet++ } else { $script:quiet = 0 }
        $script:before = $now
        $script:quiet -ge 3
    } 30
    Check ([bool]$still) ('it has nothing left to do, {0:n1} s after its window' -f ((Get-Date) - $t).TotalSeconds)
    [Native]::Guard()
    # The keyboard that another step chose stays for the next windows.
    [Native]::UseLayout($w.Handle, '00000409'); Start-Sleep -Milliseconds 300
    $w
}
function Gone([double]$seconds = 15) { [bool](Wait { @(Ours).Count -eq 0 } $seconds) }
function Invoke-Office([string[]]$a) {
    $p = Start-Process -FilePath $Exe -ArgumentList @($a | ForEach-Object { "`"$_`"" }) -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "rustyoffice $($a -join ' ') ended with $($p.ExitCode)" }
}
# The text of a document, by way of the program itself.
function Read-Office([string]$file, [string]$kind) {
    $to = Join-Path $Work "read-$([guid]::NewGuid().ToString('n')).$kind"
    Invoke-Office '--convert', $file, $to
    if ($kind -ne 'odp') { return Get-Content -Raw -Encoding utf8 $to }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($to)
    try { [IO.StreamReader]::new($z.GetEntry('content.xml').Open()).ReadToEnd() } finally { $z.Dispose() }
}
function Copy-Sample([string]$name, [string]$as = $name) { $f = Join-Path $Work $as; Copy-Item (Join-Path $Samples $name) $f -Force; $f }
# What a grid of points of a window has in a screenshot, which it lets go of.
function Look([Drawing.Bitmap]$b, [Win]$w) {
    $x, $y, $cx, $cy = [Native]::ClientOnScreen($w.Handle)
    $colours = [Collections.Generic.HashSet[int]]::new()
    $black = 0; $n = 0
    foreach ($i in 0..79) { foreach ($j in 0..59) {
        $px = $x + [int](($i + .5) * $cx / 80); $py = $y + [int](($j + .5) * $cy / 60)
        if ($px -ge 0 -and $py -ge 0 -and $px -lt $b.Width -and $py -lt $b.Height) {
            $c = $b.GetPixel($px, $py).ToArgb(); [void]$colours.Add($c); $n++
            if (($c -band 0xFFFFFF) -eq 0) { $black++ }
        }
    } }
    $b.Dispose()
    @{ Colours = $colours.Count; Black = $black; Points = $n }
}
# The window is painted whole: something other than a flat colour in each part of it.
function Check-Painted([Win]$w, [string]$name) {
    [Native]::Guard()
    $l = Look (Shot $name) $w
    Check ($l.Colours -ge 5 -and $l.Black -lt $l.Points / 4) "painted ($($l.Colours) colours, $($l.Black) of $($l.Points) points black)"
}
function Check-Inside([Win]$w) {
    $l, $t, $r, $b = [Native]::Free($w.Handle)
    # The invisible borders of a window stick out some pixels.
    $e = 12 * $w.Dpi / 96
    Check ($w.Left -ge $l - $e -and $w.Top -ge $t - $e -and $w.Right -le $r + $e -and $w.Bottom -le $b + $e) "all of it on the screen: $($w.Left),$($w.Top) to $($w.Right),$($w.Bottom) in $l,$t to $r,$b"
}
function Modified([string]$name) { [bool](Windows "• *$name*") }
function Save([string]$name) {
    Press Ctrl, S
    Check ([bool](Wait { (Windows "*$name*") -and -not (Modified $name) } 10)) 'Ctrl+S saves (the mark of the title goes)'
}
function Close-Office {
    Press Alt, F4
    Check (Gone) 'Alt+F4 closes and no process is left'
}
function Step([string]$name, [scriptblock]$what) {
    if ($name -notlike "*$Only*") { return }
    $script:step = $name
    Write-Host "::group::$name"
    $t = Get-Date
    # Again, if the machine did not let it be done. What failed before that still counts.
    foreach ($n in 1..3) {
        $again = $false
        try { & $what } catch {
            $again = $n -lt 3 -and "$_".Contains('TAKEN:')
            if ($again) { Write-Host "::warning::$($name): from the start again ($n of 3): $_" }
            else { Check $false "$_ ($($_.InvocationInfo.ScriptLineNumber))" }
        }
        # The next one starts clean.
        Tidy notepad
        Stop-Ours
        if (-not $again) { break }
    }
    Write-Host ("  {0:n1} s" -f ((Get-Date) - $t).TotalSeconds)
    Write-Host '::endgroup::'
}

Write-Host "Screen: $([Native]::Screen(0, 0)), then $([Native]::Screen(1920, 1080)). $([Environment]::OSVersion.VersionString), $([Runtime.InteropServices.RuntimeInformation]::OSArchitecture)"
Write-Host "In front: $(([Native]::Windows(@()) | Where-Object Handle -eq ([Native]::GetForegroundWindow())).Title)"
(Shot 'desktop').Dispose()
Tidy
Start-Sleep 1
$script:base = @([Native]::Windows(@()) | Where-Object { $_.Title -and [Native]::Minimises($_.Handle) } | ForEach-Object Handle)

Step 'launcher' {
    $w = Start-Office @() 'RustyOffice'
    Check ($w.Width -eq 760 -and $w.Height -eq 480) "size $($w.Width)x$($w.Height)"
    Check ([Native]::HasIcon($w.Handle, 0) -and [Native]::HasIcon($w.Handle, 1)) 'has its icon, small and large'
    Check-Painted $w 'launcher'
    Check-Inside $w
    Close-Office
}
Step 'writer' {
    $f = Copy-Sample 'report.docx'
    $w = Start-Office $f '*report.docx*RustyWriter'
    Check (@(Windows).Count -eq 1) "only its window: $((Windows | ForEach-Object Title) -join ' | ')"
    Check ($w.Width -eq 1180 -and $w.Height -eq 800) "size $($w.Width)x$($w.Height)"
    Check ([Native]::HasIcon($w.Handle, 0) -and [Native]::HasIcon($w.Handle, 1)) 'has its icon, small and large'
    Check-Inside $w
    Check-Painted $w 'writer opened'
    # Nothing to do: no processor.
    $a = Used; Start-Sleep 4; $b = Used
    Check ($b - $a -lt 100) "at rest uses $($b - $a) ms of processor in 4 s"
    Press Ctrl, End
    Press Enter
    [Native]::Type('Typed by hand in a Real Window: 1 + 1 = 2.')
    Check ([bool](Wait { Modified 'report.docx' } 5)) 'the title says it has changes'
    Check-Painted $w 'writer typed'
    Save 'report.docx'
    Close-Office
    Check ((Read-Office $f 'txt').Contains('Typed by hand in a Real Window: 1 + 1 = 2.')) 'the file has what was typed'
}
Step 'calc' {
    $f = Copy-Sample 'budget.xlsx'
    $w = Start-Office $f '*budget.xlsx*RustyCalc'
    Check-Painted $w 'calc opened'
    Press Ctrl, Home
    [Native]::Type('Real window'); Press Enter
    [Native]::Type('=20*3+4'); Press Enter
    Check-Painted $w 'calc typed'
    Save 'budget.xlsx'
    Close-Office
    $t = Read-Office $f 'csv'
    Check ($t.Contains('Real window') -and $t -match '(?m)^"?64\b') "the file has what was typed: $($t.Substring(0, [Math]::Min(80, $t.Length)))"
}
Step 'impress' {
    $f = Copy-Sample 'pitch.pptx'
    $w = Start-Office $f '*pitch.pptx*RustyImpress'
    Check-Painted $w 'impress opened'
    # The first shape, its text whole, and another one.
    Press Tab; Press Enter
    [Native]::Type('Titled by hand')
    Press Esc
    Check-Painted $w 'impress typed'
    Save 'pitch.pptx'
    # The slide show takes the whole screen and gives it back.
    [Native]::Chord([uint16[]]0x74); Start-Sleep 2
    $s = [Native]::Screen(0, 0) -split 'x'
    $full = Windows | Where-Object { $_.Width -eq $s[0] -and $_.Height -eq $s[1] }
    Check ([bool]$full) 'F5 takes the whole screen'
    (Shot 'impress show').Dispose()
    Press Esc; Start-Sleep 1
    $w = Get-Window '*pitch.pptx*'
    Check ($w.Width -eq 1180 -and $w.Height -eq 800) "after the show, its size: $($w.Width)x$($w.Height)"
    Check-Painted $w 'impress after show'
    Close-Office
    Check ((Read-Office $f 'odp').Contains('Titled by hand')) 'the file has what was typed'
}
Step 'spanish keyboard' {
    $f = Copy-Sample 'report.docx' 'keys.docx'
    $w = Start-Office $f '*keys.docx*'
    [Native]::UseLayout($w.Handle, '0000040A'); Start-Sleep 1
    Press Ctrl, End; Press Enter
    # Keys with Shift and with the right Alt.
    [Native]::Type('Año ñand @#[]{}€ ¿?¡! x ')
    # The accent is a dead key: with a vowel, and twice.
    foreach ($k in 'a', 'E', 'u') { [Native]::Chord([uint16[]]0xDE); [Native]::Type($k) }
    [Native]::Type('.'); [Native]::Chord([uint16[]]0xDE); [Native]::Chord([uint16[]]0xDE); [Native]::Type('.')
    Check-Painted $w 'spanish keyboard'
    Save 'keys.docx'
    Close-Office
    $t = Read-Office $f 'txt'
    foreach ($x in 'Año ñand', '@#[]{}€ ¿?¡!', 'áÉú.', '.´´.') {
        Check ($t.Contains($x)) "typed «$x»: $(($t.TrimEnd() -split "`n")[-1])"
    }
}
Step 'russian keyboard' {
    $f = Copy-Sample 'report.docx' 'cyrillic.docx'
    $w = Start-Office $f '*cyrillic.docx*'
    [Native]::UseLayout($w.Handle, '00000419'); Start-Sleep 1
    Press Ctrl, End; Press Enter
    $word = 'привет'
    [Native]::Type($word)
    # Control and the key where S is in Latin.
    Save 'cyrillic.docx'
    Close-Office
    Check ((Read-Office $f 'txt').Contains($word)) 'the file has what was typed'
}
Step 'emoji panel' {
    $f = Copy-Sample 'report.docx' 'emoji.docx'
    $w = Start-Office $f '*emoji.docx*'
    Press Ctrl, End; Press Enter
    $s = 'aé→😀z'
    [Native]::Unicode($s)
    Check-Painted $w 'emoji'
    Save 'emoji.docx'
    Close-Office
    Check ((Read-Office $f 'txt').Contains($s)) 'characters without a key arrive, also those of two units'
}
Step 'clipboard and save as' {
    $note = Join-Path $Work 'note.txt'
    $from = 'From Notepad: café 12'
    [IO.File]::WriteAllText($note, "$from`r`n")
    $n = Start-Process (Join-Path $env:WINDIR 'System32\notepad.exe') -ArgumentList "`"$note`"" -PassThru
    $nw = Wait { [Native]::Windows(@()) | Where-Object { $_.Class -eq 'Notepad' } | Select-Object -First 1 }
    if (-not $nw) { throw 'Notepad did not open' }
    Bring $nw.Handle
    # Its window comes some seconds before its text.
    $ok = Wait { Start-Sleep -Milliseconds 700; Press Ctrl, A; Press Ctrl, C; Start-Sleep -Milliseconds 300; "$(Get-Clipboard -Raw)".Trim() -eq $from } 20
    Check ([bool]$ok) 'Notepad copied'
    $w = Start-Office '--component', 'rustywriter', '--new' '*RustyWriter' 5
    Press Ctrl, V; Press Enter
    [Native]::Type('Copied from RustyWriter')
    Press Shift, Home; Press Ctrl, C; Start-Sleep -Milliseconds 300
    Check ((Get-Clipboard -Raw) -eq 'Copied from RustyWriter') "another program reads the text: $(Get-Clipboard -Raw)"
    $formats = [Windows.Forms.Clipboard]::GetDataObject().GetFormats()
    Check ($formats -contains 'HTML Format') "and with its format: $($formats -join ', ')"
    $html = [Windows.Forms.Clipboard]::GetText([Windows.Forms.TextDataFormat]::Html)
    Check ($html -match 'StartFragment' -and $html.Contains('Copied from RustyWriter')) "the HTML is whole ($($html.Length))"
    Bring $nw.Handle; Start-Sleep -Milliseconds 500
    Press Ctrl, End; Press Ctrl, V; Press Ctrl, S; Start-Sleep 1
    Check ((Get-Content -Raw $note).Contains('Copied from RustyWriter')) 'Notepad pastes it'
    # The first time it is saved Windows asks where.
    Bring $w.Handle; Start-Sleep -Milliseconds 500
    Press Ctrl, S
    $d = Wait { [Native]::Windows([uint32[]]@(Ours | ForEach-Object Id)) | Where-Object Class -eq '#32770' | Select-Object -First 1 } 15
    if (-not $d) { throw 'there is no dialog to save' }
    Start-Sleep 1
    (Shot 'save as').Dispose()
    $f = Join-Path $Work 'saved by hand.docx'
    Remove-Item $f -ErrorAction SilentlyContinue
    # Its name is chosen whole when it opens. The accent has no key here. The dialog goes with
    # Enter still down: it is not for the document, where there is something selected.
    [Native]::Unicode($f); [Native]::Hold($VK.Enter, 1200)
    Get-Window '*saved by hand.docx*RustyWriter' 10 | Out-Null
    Check (Test-Path $f) 'the dialog of the system saves where it was told'
    Check ([Native]::Answers($w.Handle)) 'the window answers after the dialog'
    # What is on the clipboard outlives the program, also if another one has it open meanwhile.
    Press Ctrl, A; Press Ctrl, C
    $open = [bool](Wait { [Native]::OpenClipboard([IntPtr]::Zero) } 3)
    try { Press Alt, F4; Start-Sleep -Milliseconds 150 } finally { if ($open) { [Native]::CloseClipboard() | Out-Null } }
    Check $open 'the clipboard was open in another program as it closed'
    Check (Gone) 'Alt+F4 closes and no process is left'
    $c = "$(Get-Clipboard -Raw)"
    Check ($c.Contains($from) -and $c.Contains('Copied from RustyWriter')) "what was copied is still there when it has closed: $($c -replace '\s+', ' ')"
    $t = Read-Office $f 'txt'
    Check ($t.Contains($from) -and $t.Contains('Copied from RustyWriter')) "the file has what was pasted and typed: $($t -replace '\s+', ' ')"
    $n | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
Step 'sizes' {
    $f = Copy-Sample 'budget.xlsx' 'sizes.xlsx'
    $w = Start-Office $f '*sizes.xlsx*'
    # Another program may make it as small as it wants; by hand it has an end (below).
    foreach ($s in @(200, 100), @(1500, 900), @(700, 500)) {
        [Native]::Place($w.Handle, 40, 40, $s[0], $s[1]); Start-Sleep -Milliseconds 700
        $w = Get-Window '*sizes.xlsx*'
        Check-Painted $w "size $($s[0])x$($s[1])"
    }
    # The border is just outside of what is painted.
    $x, $y, $cx, $cy = [Native]::ClientOnScreen($w.Handle)
    [Native]::Drag($x + $cx + 2, $y + $cy + 2, $x + 100, $y + 60); Start-Sleep -Milliseconds 700
    $w = Get-Window '*sizes.xlsx*'
    Check ($w.Width -lt 700 -and $w.Height -lt 500) "its corner is dragged: $($w.Width)x$($w.Height)"
    Check-Painted $w 'as small as it can be'
    Check ($w.Width -ge 420 -and $w.Height -ge 300) "no smaller than it can be: $($w.Width)x$($w.Height)"
    Press Win, Up; Start-Sleep 1
    if (-not [Native]::IsZoomed($w.Handle)) { [Native]::ShowWindow($w.Handle, 3) | Out-Null; Start-Sleep 1 }
    $w = Get-Window '*sizes.xlsx*'
    Check ($w.Width -ge 1900) "maximised: $($w.Width)x$($w.Height)"
    Check-Inside $w
    Check-Painted $w 'maximised'
    [Native]::ShowWindow($w.Handle, 6) | Out-Null; Start-Sleep 1
    Check ([Native]::IsIconic($w.Handle)) 'minimised'
    # Opening another file brings it back, in the same window.
    $g = Copy-Sample 'budget.xlsx' 'second.xlsx'
    $o = Open-Watched $g '*second.xlsx*'
    $w = $o.Window
    Start-Sleep 1
    Check (@(Windows).Count -eq 1 -and @(Ours).Count -eq 1) 'the second file goes to the same window'
    Check (-not [Native]::IsIconic($w.Handle)) 'it is no longer minimised'
    if ($o.How -eq 'taken') { Write-Host "::warning::another program took the front, not known if ours would: $($o.Who)" }
    else { Check ($o.How -eq 'front') "and it is in front: $($o.Who)" }
    Check-Painted $w 'second file'
    Close-Office
}
Step 'asks before closing' {
    $f = Copy-Sample 'report.docx' 'unsaved.docx'
    $w = Start-Office $f '*unsaved.docx*'
    [Native]::Type('Never saved')
    Press Alt, F4; Start-Sleep 1
    Check (@(Ours).Count -eq 1) 'it does not close'
    Check-Painted $w 'asks before closing'
    Press Esc; Start-Sleep -Milliseconds 500
    Check (Modified 'unsaved.docx') 'Esc leaves everything as it was'
    # From Save to Don't save.
    Press Alt, F4; Start-Sleep -Milliseconds 500; Press Right; Press Enter
    Check (Gone) 'without saving, it closes'
    Check (-not (Read-Office $f 'txt').Contains('Never saved')) 'and the file is as it was'
}
Step 'the session ends' {
    $f = Copy-Sample 'report.docx' 'session.docx'
    $before = (Get-FileHash $f).Hash
    $w = Start-Office $f '*session.docx*'
    Press Ctrl, End; Press Enter
    [Native]::Type('Written before the session ended')
    Check ([bool](Wait { Modified 'session.docx' } 5)) 'the title says it has changes'
    # A comment half written too.
    Press Ctrl, Alt, C; Start-Sleep -Milliseconds 500
    [Native]::Type('half a comment')
    Check-Painted $w 'session ends'
    $copies = { @(foreach ($d in $env:APPDATA, $env:LOCALAPPDATA) { Get-ChildItem -Recurse -File (Join-Path $d 'rustyoffice') -Filter '*.docx' -ErrorAction SilentlyContinue }) }
    Check (@(& $copies).Count -eq 0) 'there is no copy yet'
    Check ([Native]::EndSession($w.Pid, $false)) 'it lets the session end'
    Start-Sleep 1
    Check ((@(Ours).Count -eq 1) -and (Modified 'session.docx')) 'if the session goes on, so does it'
    $t = Get-Date
    [Native]::EndSession($w.Pid, $true) | Out-Null
    Check (Gone 5) ('it ended, {0:n1} s after it was told' -f ((Get-Date) - $t).TotalSeconds)
    $c = @(& $copies)
    Check ($c.Count -eq 1) "it left a copy: $($c.Name -join ', ')"
    Check ((Get-FileHash $f).Hash -eq $before) 'and the file as it was'
    if ($c.Count) {
        $g = Join-Path $Work 'copy.docx'; Copy-Item $c[0].FullName $g -Force
        Check ((Read-Office $g 'txt').Contains('Written before the session ended')) 'the copy has what was typed'
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $z = [IO.Compression.ZipFile]::OpenRead($g)
        try { $e = $z.GetEntry('rustyoffice/unaccepted.txt'); $said = if ($e) { [IO.StreamReader]::new($e.Open()).ReadToEnd() } } finally { $z.Dispose() }
        Check ("$said".Contains('half a comment')) "and the comment that was half written: $said"
    }
    $w = Start-Office @('--component', 'rustywriter') '*RustyWriter' 5
    Check-Painted $w 'session offered again'
}
Step 'scale of 150' {
    if (-not [Native]::Scale(2)) { Write-Host '::warning::this screen has no other scale: not tested'; return }
    try {
        Start-Sleep 2
        $f = Copy-Sample 'report.docx' 'scale.docx'
        $w = Start-Office $f '*scale.docx*'
        if ($w.Dpi -eq 96) { Write-Host '::warning::the scale did not change: not tested'; return }
        Write-Host "  $($w.Dpi) dots per inch, $($w.Width)x$($w.Height)"
        Check ($w.Width -eq [int](1180 * $w.Dpi / 96)) 'as wide as with 100 %, in its own points'
        Check-Inside $w
        Check-Painted $w 'scale 150'
        # And with the window open.
        [Native]::Scale(0) | Out-Null; Start-Sleep 2
        $w = Get-Window '*scale.docx*'
        Check ($w.Dpi -eq 96 -and $w.Width -lt 1300) "back at 100 %: $($w.Dpi), $($w.Width)x$($w.Height)"
        Check-Painted $w 'scale back to 100'
        Close-Office
    } finally { [Native]::Scale(0) | Out-Null; Start-Sleep 1 }
}
Step 'small screen' {
    Write-Host "  $([Native]::Screen(1024, 768))"
    try {
        Start-Sleep 1
        $w = Start-Office (Copy-Sample 'pitch.pptx' 'small.pptx') '*small.pptx*'
        Check-Inside $w
        Check-Painted $w 'small screen'
        Close-Office
    } finally { [Native]::Screen(1920, 1080) | Out-Null; Start-Sleep 1 }
}
Step 'print' {
    $driver = 'Microsoft Print To PDF'
    if (-not (Get-PrinterDriver -Name $driver -ErrorAction SilentlyContinue)) {
        Write-Host "::warning::there is no «$driver» on this machine: not tested"; return
    }
    # A printer like it that leaves its file here instead of asking where.
    $pdf = Join-Path ([IO.Path]::GetTempPath()) "printed-$PID.pdf"
    if (-not (Get-Printer -Name 'Window test' -ErrorAction SilentlyContinue)) {
        Add-PrinterPort -Name $pdf
        Add-Printer -Name 'Window test' -DriverName $driver -PortName $pdf
    }
    (New-Object -ComObject WScript.Network).SetDefaultPrinter('Window test')
    $w = Start-Office (Copy-Sample 'report.docx' 'print.docx') '*print.docx*'
    Press Ctrl, P; Start-Sleep 3
    Check-Painted $w 'print dialog'
    Press Enter
    $whole = { (Test-Path $pdf) -and (Get-Item $pdf).Length -gt 5000 }
    Check ([bool](Wait $whole 60)) 'the printer got it'
    Start-Sleep 1
    Check-Painted $w 'printed'
    if (Test-Path $pdf) { Copy-Item $pdf (Join-Path $Out 'printed.pdf') -ErrorAction SilentlyContinue }
    Close-Office
}

Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
if ($failures.Count) {
    Write-Host "`n$($failures.Count) FAILED:"
    $failures | ForEach-Object { Write-Host "  $_" }
    exit 1
}
Write-Host 'WINDOW TEST OK'
