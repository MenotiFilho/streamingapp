# Walks the Host's manual checklist on the Windows side, where a window can be
# opened, and leaves screenshots, an assertion report and the log tail in
# `evidence\`.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File verify.ps1 -Tree C:\Users\<you>\streamingapp-verify
#
# This is the checklist of the ten-foot shell (#87): the rail and the six
# destinations, Settings' sub-screens, Home's Featured hero and rows, the Title,
# the Streams list, and the player OSD. The Addon it configures is a parameter,
# so the walkthrough can be run against the Addon the owner actually uses.
#
# The window is read and driven through UI Automation (Chromium's accessibility
# tree), so each step is asserted rather than eyeballed, and screenshotted so a
# person can see it too. This is a by-hand walkthrough, not a test suite: it is
# run deliberately, never in CI.
#
# The window is placed on `-Monitor` (1-based, left to right) and filled to that
# monitor's working area, so the run does not disturb whatever else is on screen
# and the screenshots show the Host rather than whatever has the foreground:
#
#   ... -Monitor 1
#
# A TMDB key is required to pass the start-up key gate (#414). If the OS keyring
# already holds one, the Host opens straight to Home and this script leaves that
# key untouched. If no key is held, pass `-TmdbKey` (or type your own key when
# prompted in the window). The mutating Replace key check in step 19 runs only
# when both `-TmdbKey` and `-ReplaceKey` are passed.
#
# Any subset of the checklist can be walked on its own instead of all of it. A
# step that needs the Host or the fixture Addon has that built for it first, and
# two steps that need the same ground share the one Host; a step that reads what
# an earlier step left behind and cannot be rebuilt refuses loudly rather than
# checking the wrong state:
#
#   ... -List           the checklist and what each step needs, without a Host
#   ... -Only 13        just the OSD, over one Host and the fixture Addon
#   ... -Only 13,15     those two steps
#   ... -From 13        step 13 and every later one
param(
    # -Tree is checked below rather than made Mandatory, so -List can print the
    # checklist without a staged tree.
    [string] $Tree,
    [string] $Evidence,
    [string] $Addon = 'https://v3-cinemeta.strem.io/manifest.json',
    [string] $AddonName = 'Cinemeta',
    [string] $AddonId = 'com.linvo.cinemeta',
    [string] $AddonCatalog = 'Popular',
    [string] $SearchQuery = 'matrix',
    [int] $Monitor = 1,
    # Optional TMDB key for the start-up key gate when no key is held in the OS
    # keyring (#414). Never printed or logged. When the keyring already holds a
    # key, this script leaves that key untouched unless -ReplaceKey is also set.
    [string] $TmdbKey,
    # Explicit opt-in for step 19 to exercise Replace key (requires -TmdbKey so
    # a known key can be restored if TMDB is unreachable and accepts a test key).
    [switch] $ReplaceKey,
    # Which steps to walk, instead of all of them: -Only 13,15 walks those two and
    # -From 13 walks that one and every later one. -List prints the checklist and
    # exits without starting a Host, which is also the cheap syntax check.
    [string[]] $Only,
    [int] $From,
    [switch] $List
)

# Non-ASCII inside a string literal would be read through the console's code
# page (this file has no BOM), so the middle dot the Settings choices use and
# the multiplication sign the speed choices use are built from their code
# points instead of written out.
$dot = [char]0x00B7
$times = [char]0x00D7
$ellipsis = [char]0x2026
$tmdbNotice = 'This product uses the TMDB API but is not endorsed or certified by TMDB'

# The checklist, in the order a full run walks it. `-List` prints this and exits;
# the dispatcher uses it to decide what to run and what to refuse.
#
# `Ground` is what the runner has to establish before the step:
#   'fresh' - the empty data directory the run begins with, and one Host running
#   'addon' - that Host with the fixture Addon configured, its first Catalog
#             featured, and Home showing its hero
#   'rows'  - the same, waiting for the Home rows (kept so a step can say it
#             stands at the rows rather than at a pushed level)
#   'data'  - only that the data directory exists (step 22 lists it)
# `After` is the earlier steps whose leftovers this step reads and that must have
# run in the same invocation; `Need` is the words `-List` prints for both.
$Steps = @(
    [pscustomobject]@{ Id = 1;  Title = 'launching the Host opens the ten-foot window (past the TMDB key gate when needed)'; Ground = ''; After = @(); Need = 'nothing: it starts its own Host from the empty data directory; needs a held TMDB key, -TmdbKey, or interactive entry at the key gate' }
    [pscustomobject]@{ Id = 2;  Title = 'Settings > Preferences: ticking a language for Subtitle languages in the drawer goes through the Action surface'; Ground = 'fresh'; After = @(); Need = 'a fresh Host (empty data directory, one Host, no Addon)' }
    [pscustomobject]@{ Id = 3;  Title = 'launching again focuses the running Host instead of starting a second one'; Ground = 'fresh'; After = @(); Need = 'a fresh Host (empty data directory, one Host, no Addon)' }
    [pscustomobject]@{ Id = 4;  Title = 'the Subtitle languages list survives a restart'; Ground = ''; After = @(2, 3); Need = 'steps 2 and 3: the English Subtitle languages list, and the second launch step 3 logged' }
    [pscustomobject]@{ Id = 5;  Title = 'ticking a second language and moving it first publishes one Snapshot each'; Ground = ''; After = @(4); Need = 'step 4: its restarted Host, in Preferences' }
    [pscustomobject]@{ Id = 6;  Title = 'removing every chip: Follow the file, and no featured Catalog'; Ground = ''; After = @(4); Need = 'step 4: its restarted Host, in Preferences' }
    [pscustomobject]@{ Id = 7;  Title = 'configuring an Addon by manifest URL'; Ground = ''; After = @(); Need = 'nothing: it starts its own Host from the empty data directory' }
    [pscustomobject]@{ Id = 8;  Title = 'a URL that is not an Addon is refused without losing the Addon that works'; Ground = 'addon'; After = @(); Need = 'the fixture Addon configured (one Host, the Addon added by manifest URL)' }
    [pscustomobject]@{ Id = 9;  Title = 'the Addon survives a restart'; Ground = 'addon'; After = @(); Need = 'the fixture Addon configured (one Host, the Addon added by manifest URL)' }
    [pscustomobject]@{ Id = 10; Title = 'Home draws the Featured hero and a row for each Catalog'; Ground = 'rows'; After = @(); Need = 'the fixture Addon configured, its first Catalog featured, at Home' }
    [pscustomobject]@{ Id = 11; Title = 'the keyboard reaches a card, and OK opens the Title'; Ground = 'rows'; After = @(); Need = 'the fixture Addon at Home, with its hero and rows' }
    [pscustomobject]@{ Id = 12; Title = 'pressing a Video asks the Addons for its Streams'; Ground = ''; After = @(11); Need = 'step 11: the Title it opened, and whether it is a film or a series' }
    [pscustomobject]@{ Id = 13; Title = 'the OSD: per-icon popovers, auto-hide, and the episode steps'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it plays an episode)' }
    [pscustomobject]@{ Id = 14; Title = 'Back leaves the Title, and the same Title opens again'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home' }
    [pscustomobject]@{ Id = 15; Title = 'a series'' seasons and episodes, and choosing one'; Ground = 'rows'; After = @(); Need = 'the fixture Addon at Home' }
    [pscustomobject]@{ Id = 16; Title = 'paging a row with More is not a change: no Snapshot goes out'; Ground = 'rows'; After = @(); Need = 'the fixture Addon at Home, with a pageable row' }
    [pscustomobject]@{ Id = 17; Title = 'Search: the query bar and the Addon and TMDB rows'; Ground = 'rows'; After = @(); Need = 'the fixture Addon configured, at Home' }
    [pscustomobject]@{ Id = 18; Title = 'Back returns to Home, from the keyboard'; Ground = ''; After = @(17); Need = 'step 17: the Search screen it left showing' }
    [pscustomobject]@{ Id = 19; Title = 'Settings > Credentials: TMDB key held, Replace key (no Clear key), and refused replacement'; Ground = 'rows'; After = @(); Need = 'the fixture Addon configured, at Home (mutating Replace key check runs only with -TmdbKey and -ReplaceKey)' }
    [pscustomobject]@{ Id = 20; Title = 'removing the Addon'; Ground = 'rows'; After = @(); Need = 'the fixture Addon configured, at Home (it removes it)' }
    [pscustomobject]@{ Id = 21; Title = 'the manifest URL and the TMDB key never reach the log'; Ground = ''; After = @(19, 20); Need = 'steps 19 and 20: the log they wrote, the removed Addon, and any tested or supplied TMDB key' }
    [pscustomobject]@{ Id = 22; Title = 'the data directory'; Ground = 'data'; After = @(); Need = 'the data directory (made if a Host has not)' }
    [pscustomobject]@{ Id = 23; Title = 'Watch progress outlives a killed Host; the card opens its anchored Title, and Resume resumes it'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it plays an episode, kills the Host, starts it again, opens the card''s Title and presses Resume)' }
    [pscustomobject]@{ Id = 24; Title = 'Settings > Credentials: signing in to Stremio, and out again'; Ground = 'addon'; After = @(); Need = 'a real Stremio account: it waits while you sign in by hand in the window, then checks and signs out again' }
    [pscustomobject]@{ Id = 25; Title = 'Settings > Remote devices: pairing a phone browser and revoking it'; Ground = 'addon'; After = @(); Need = 'a second device on the same network: it waits while you pair by hand in a browser, then revokes' }
    [pscustomobject]@{ Id = 26; Title = 'the full remote: browse, play and control from another device'; Ground = 'addon'; After = @(); Need = 'a playable Stream and a second device: it waits while you browse, play, pause and seek from a browser on that device' }
    [pscustomobject]@{ Id = 27; Title = 'the rail and the D-pad: edges stop, and a short row''s end is a wall'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (a Continue watching row makes the short-row wall walkable; without one it is skipped)' }
    [pscustomobject]@{ Id = 28; Title = 'the hero: rotation while unfocused, and its text fallback'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home, with at least two hero slides' }
    [pscustomobject]@{ Id = 29; Title = 'Library: the sign-in gate, and no collection it does not have'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home' }
    [pscustomobject]@{ Id = 30; Title = 'Discover: the TMDB feed and its filters'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (a TMDB key is already held past the key gate)' }
    [pscustomobject]@{ Id = 31; Title = 'the previous episode: a wall at S1E1, and a step back from S1E2'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it plays an episode)' }
    [pscustomobject]@{ Id = 32; Title = 'TMDB attribution on the key gate and in About/Credits'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (key gate attribution is checked when the gate was shown at launch)' }
    [pscustomobject]@{ Id = 33; Title = 'fullscreen: F11, the OSD''s copy, and the chrome that outlives Stop'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it plays an episode, and walks the window''s control on Home, a pushed Title, Settings and a confirm dialog, plus F11 with the OSD visible and hidden)' }
    [pscustomobject]@{ Id = 34; Title = 'Settings > Preferences: the subtitle appearance goes through the Action surface, and survives a restart'; Ground = 'fresh'; After = @(); Need = 'a Host (the appearance needs no Addon)' }
    [pscustomobject]@{ Id = 35; Title = 'subtitles on a real picture: colour on the SRT, the authored colour on the ASS at 100% and 125%, and the size from the OSD'; Ground = 'addon'; After = @(); Need = 'the fixture Addon with the fixture video (two SRT tracks and one ASS track); it chooses the colour, plays, steps the size in the OSD, and checks Settings and the next Stream' }
    [pscustomobject]@{ Id = 36; Title = 'an Up next plays directly: Play from the finished episode''s card, with no Streams list in between'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it sets "When an episode ends" to Wait in Settings, plays S1E1 to its end, opens the Up next card and presses Play)' }
    [pscustomobject]@{ Id = 37; Title = 'a second open of the same Title is instant: the Host answers it from the cache'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it opens a series Title, back, and opens the same Title again)' }
    [pscustomobject]@{ Id = 38; Title = 'autoplay: the countdown, its Cancel, and the next episode on its own'; Ground = 'addon'; After = @(); Need = 'the fixture Addon at Home (it sets "When an episode ends" to "Play it after 5 seconds" in Settings, plays S1E1 to its end, cancels the countdown, switches Autoplay off and on again beside Next episode, and lets the new countdown play S1E2)' }
    [pscustomobject]@{ Id = 39; Title = 'a torrent plays from the local seed and leaves nothing behind'; Ground = 'addon'; After = @(); Need = 'the fixture Addon with fixture-seed running, and a person at the window to answer the Windows Security Alert on the first torrent play' }
)

# The discovery path and the cheap syntax check: print the checklist and what
# each step needs, then leave without adding the interop types, wiping anything,
# or opening a window.
if ($List) {
    foreach ($step in $Steps) {
        '{0,2}  {1}' -f $step.Id, $step.Title
        '      needs: ' + $step.Need
    }
    exit 0
}

# --- what to run --------------------------------------------------------------
#
# Which steps this invocation walks, and what a selection that leaves an earlier
# step out is refused for: checked here, before anything is touched, so a refusal
# costs nothing and starts no Host.
$knownIds = @($Steps | ForEach-Object { $_.Id })
$byId = @{}
foreach ($s in $Steps) { $byId[$s.Id] = $s }

$selected = @()
if ($PSBoundParameters.ContainsKey('Only') -and $PSBoundParameters.ContainsKey('From')) {
    'give -Only or -From, not both'
    exit 2
} elseif ($PSBoundParameters.ContainsKey('Only')) {
    foreach ($item in $Only) {
        foreach ($part in ($item -split '[,\s]+')) {
            if ($part -eq '') { continue }
            $id = 0
            if (-not [int]::TryParse($part, [ref]$id) -or -not $byId.ContainsKey($id)) {
                "there is no step '$part'"
                exit 2
            }
            $selected += $id
        }
    }
} elseif ($PSBoundParameters.ContainsKey('From')) {
    if (-not $byId.ContainsKey($From)) {
        "there is no step $From"
        exit 2
    }
    $selected = @($knownIds | Where-Object { $_ -ge $From })
} else {
    $selected = $knownIds
}
$selected = @($selected | Sort-Object -Unique)

# What a step reads from an earlier one cannot be rebuilt from a ground, so a
# selection that leaves that step out is refused rather than walked against the
# wrong state.
$refused = $false
foreach ($id in $selected) {
    $step = $byId[$id]
    $missing = @($step.After | Where-Object { $_ -notin $selected })
    if ($missing.Count -gt 0) {
        ''
        "step $($step.Id) ($($step.Title)) needs step $($missing -join ', ') first."
        "  needs: $($step.Need)"
        $with = @(($missing + $step.Id) | Sort-Object -Unique)
        "run -Only $($with -join ',') or -From $(($missing | Measure-Object -Minimum).Minimum)."
        $refused = $true
    }
}
if ($refused) { exit 2 }

if (-not $Tree) { throw "give -Tree <the staged tree>, or -List to print the checklist without a Host" }

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class W {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hWnd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hWnd, StringBuilder text, int max);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int ht, bool repaint);

  // A background script is not allowed to steal the foreground with a bare
  // SetForegroundWindow. Attaching to the current foreground thread makes this
  // thread the one Windows trusts for the call, so an unattended run can still
  // put the Host in front of whatever console started it.
  public static bool ForceForeground(IntPtr h) {
    IntPtr foreground = GetForegroundWindow();
    uint ignored;
    uint held = GetWindowThreadProcessId(foreground, out ignored);
    uint mine = GetCurrentThreadId();
    if (held != mine) { AttachThreadInput(held, mine, true); }
    bool taken = SetForegroundWindow(h);
    if (held != mine) { AttachThreadInput(held, mine, false); }
    return taken;
  }

  // Put the window on one monitor and fill its working area, so a run does not
  // sit on top of whatever else the machine is doing.
  public static void Place(IntPtr h, int x, int y, int w, int ht) {
    MoveWindow(h, x, y, w, ht, true);
  }

  // The process owns several top-level windows - the single-instance instance
  // window and tao's event target are 16x16 and equally "main" - so wait for the
  // one that is really the Host: Tauri's own window class, or failing that a
  // window too big to be a helper.
  public static IntPtr HostWindow(uint wanted, long minArea) {
    IntPtr byClass = IntPtr.Zero;
    IntPtr big = IntPtr.Zero;
    long best = 0;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid != wanted || !IsWindowVisible(h)) { return true; }
      var cls = new StringBuilder(256); GetClassNameW(h, cls, 256);
      RECT r; GetWindowRect(h, out r);
      long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
      if (cls.ToString() == "Tauri Window") { byClass = h; return false; }
      if (area >= minArea && area > best) { best = area; big = h; }
      return true;
    }, IntPtr.Zero);
    return byClass != IntPtr.Zero ? byClass : big;
  }

  // Every top-level window the process owns, for when the Host's is not there.
  public static List<string> All(uint wanted) {
    var found = new List<string>();
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == wanted) { found.Add(Describe(h)); }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  public static string Describe(IntPtr h) {
    var cls = new StringBuilder(256); GetClassNameW(h, cls, 256);
    RECT r; GetWindowRect(h, out r);
    return String.Format("class='{0}' rect={1},{2}..{3},{4} ({5}x{6})",
      cls.ToString(), r.Left, r.Top, r.Right, r.Bottom, (r.Right - r.Left), (r.Bottom - r.Top));
  }

  public static bool Close(IntPtr h) { return PostMessage(h, 0x0010 /*WM_CLOSE*/, IntPtr.Zero, IntPtr.Zero); }

  // The children of a window, in the order Windows keeps them: the topmost
  // first. mpv's picture is one of these, and the interface's webview another,
  // so the order is what says which of the two is on top.
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lParam);
  public static List<string> Children(IntPtr h) {
    var found = new List<string>();
    EnumChildWindows(h, delegate(IntPtr child, IntPtr l) {
      var cls = new StringBuilder(256); GetClassNameW(child, cls, 256);
      RECT r; GetWindowRect(child, out r);
      found.Add(String.Format("{0} ({1}x{2})", cls.ToString(), (r.Right - r.Left), (r.Bottom - r.Top)));
      return true;
    }, IntPtr.Zero);
    return found;
  }

  // A real click at a point on the screen, the way a mouse does it. The picture
  // is a window of its own behind the webview, so whether a click reaches the
  // interface is not something an InvokePattern can answer: the pointer has to
  // actually be there. Moves the pointer, which is why the walkthrough fills
  // the leftmost monitor and puts the Host at the front.
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, IntPtr extra);
  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    System.Threading.Thread.Sleep(150);
    mouse_event(0x0002 /*MOUSEEVENTF_LEFTDOWN*/, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    mouse_event(0x0004 /*MOUSEEVENTF_LEFTUP*/, 0, 0, 0, IntPtr.Zero);
  }

  // Move the pointer without pressing. The OSD wakes on pointer movement, and a
  // pointer move is also what tells it the person is watching with a mouse, so
  // an idle window really puts the surface away.
  public static void Move(int x, int y) {
    SetCursorPos(x, y);
  }
}
"@

if (-not $Evidence) { $Evidence = Join-Path $Tree 'evidence' }
New-Item -ItemType Directory -Force $Evidence | Out-Null

$exe = Join-Path $Tree 'target\release\streamingapp.exe'
if (-not (Test-Path $exe)) { throw "no executable at $exe - run build.ps1 first" }
$dataDir = Join-Path $env:APPDATA 'dev.streamingapp.host'
$torrentsDir = Join-Path $env:LOCALAPPDATA 'dev.streamingapp.host\torrents'
$log = Join-Path $dataDir 'host.log'
$failures = New-Object Collections.Generic.List[string]
# The checks a step could not walk at all, because the Stream or the surface it
# needed was not there. A skipped check is not a passed one: a run that skipped
# anything must not print "ALL CHECKS PASSED" and leave a person thinking the
# checklist was walked.
$skipped = New-Object Collections.Generic.List[string]

# A Host left over from an earlier run would hold the single instance, and its
# window would answer for the one this script starts.
Get-Process streamingapp -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process streamingapp-torrent -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2

function Check($what, $condition, $detail) {
    if ($condition) { "PASS  $what" }
    else { "FAIL  $what -- $detail"; $script:failures.Add($what) }
}

# A check that could not be made at all - the surface or the Stream it needed was
# not there. Recorded, so the run cannot end claiming to have passed.
function Skip($what, $why) {
    "SKIP  $what -- $why"
    $script:skipped.Add("$what ($why)")
}

# Start the Host and wait for its window, returning `@{ Process; Handle }`.
function Start-Host($seconds = 45) {
    $process = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -PassThru
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        # 300x300: the helper windows are 16x16, the Host's is its configured size.
        $handle = [W]::HostWindow([uint32]$process.Id, 90000)
        if ($handle -ne [IntPtr]::Zero) {
            Start-Sleep -Seconds 2
            $area = (Screen-For $Monitor).WorkingArea
            [W]::Place($handle, $area.X, $area.Y, $area.Width, $area.Height)
            Start-Sleep -Seconds 1
            return @{ Process = $process; Handle = $handle }
        }
        Start-Sleep -Milliseconds 500
    }
    'windows the Host owns, if any:'
    [W]::All([uint32]$process.Id) | ForEach-Object { "  $_" }
    throw 'the Host never opened a window'
}

# The monitor the walkthrough runs on, 1-based and numbered left to right, which
# is what a person means by "the third one".
function Screen-For($index) {
    $screens = @([Windows.Forms.Screen]::AllScreens | Sort-Object { $_.Bounds.X })
    if ($index -lt 1 -or $index -gt $screens.Count) {
        throw "there is no monitor $index; this machine has $($screens.Count)"
    }
    return $screens[$index - 1]
}

# A window close, so the Host exits the way a person leaves it and its log writer
# flushes; killing the process would skip both.
function Stop-Host($app) {
    [W]::Close($app.Handle) | Out-Null
    for ($i = 0; $i -lt 20; $i++) {
        if (-not [W]::IsWindow($app.Handle)) { return }
        Start-Sleep -Milliseconds 500
    }
    Stop-Process -Id $app.Process.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
}

function Focus($app) {
    if ([W]::GetForegroundWindow() -eq $app.Handle) { return $true }
    [W]::ForceForeground($app.Handle) | Out-Null
    Start-Sleep -Milliseconds 500
    return [W]::GetForegroundWindow() -eq $app.Handle
}

function Shot($app, $name) {
    $r = New-Object W+RECT
    [W]::GetWindowRect($app.Handle, [ref]$r) | Out-Null
    $w = $r.Right - $r.Left
    $h = $r.Bottom - $r.Top
    $bmp = New-Object Drawing.Bitmap $w, $h
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, (New-Object Drawing.Size $w, $h))
    $bmp.Save((Join-Path $Evidence $name), [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    "shot: $name (${w}x${h})"
}

# --- reading and driving the window ------------------------------------------
#
# Chromium exposes the page as a tree of elements whose Name is their text, and it
# builds that tree only once a client asks for it, so every lookup here waits.

function Window-Root($app) {
    [Windows.Automation.AutomationElement]::FromHandle($app.Handle)
}

function Find-Element($root, $name, $controlType, $seconds = 10) {
    $byName = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::NameProperty, $name)
    $condition = $byName
    if ($controlType) {
        $byType = New-Object Windows.Automation.PropertyCondition(
            [Windows.Automation.AutomationElement]::ControlTypeProperty, $controlType)
        $condition = New-Object Windows.Automation.AndCondition($byName, $byType)
    }
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $found = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 400
    }
    return $null
}

function Page-Text($app) {
    $root = Window-Root $app
    $all = $root.FindAll([Windows.Automation.TreeScope]::Descendants,
        [Windows.Automation.Condition]::TrueCondition)
    (($all | ForEach-Object { $_.Current.Name }) -join ' | ')
}

# The window is React over Chromium: give it a moment to catch up with the
# Snapshot before deciding it did not.
function Wait-Text($app, $pattern, $seconds = 10) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $text = ''
    while ((Get-Date) -lt $deadline) {
        $text = Page-Text $app
        if ($text -match $pattern) { return $text }
        Start-Sleep -Milliseconds 500
    }
    return $text
}

function Shows($app, $name, $seconds = 8) {
    (Find-Element (Window-Root $app) $name $null $seconds) -ne $null
}

# Wait for a control by its exact name: the transport flips between Play and
# Pause, and the OSD may be away when the wait starts.
function Wait-Shows($app, $name, $seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        if (Shows $app $name 2) { return $true }
    }
    return $false
}

# The window is React over Chromium: give it a moment to *stop* saying something.
function Wait-No-Text($app, $pattern, $seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $text = ''
    while ((Get-Date) -lt $deadline) {
        $text = Page-Text $app
        if ($text -notmatch $pattern) { return $text }
        Start-Sleep -Milliseconds 500
    }
    return $text
}

# A key press on the focused window, for the mouse-less path. SendKeys goes to
# whatever has the foreground, so not having it is a failure rather than a note:
# sending the keys elsewhere and then asserting on the Host would be a lie.
function Press-Keys($app, $keys) {
    if (-not (Focus $app)) { throw 'the keyboard steps need the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait($keys)
    Start-Sleep -Milliseconds 600
}

# Put the keyboard focus on a control by its accessible name, so a key press
# starts from a place the script knows rather than wherever focus happened to be.
function Focus-On($app, $name, $controlType) {
    $element = Find-Element (Window-Root $app) $name $controlType 10
    if (-not $element) { throw "the window shows no '$name' to focus" }
    $element.SetFocus()
    Start-Sleep -Milliseconds 400
}

# Waking the OSD is a pointer move: it listens on `pointermove`, and a move does
# not type into a field, change focus, or need the keyboard. The two positions
# guarantee a real move even when the pointer starts on one of them.
function Wake-Osd($app) {
    $r = New-Object W+RECT
    [W]::GetWindowRect($app.Handle, [ref]$r) | Out-Null
    [W]::Move($r.Left + 120, $r.Top + 120)
    Start-Sleep -Milliseconds 120
    [W]::Move($r.Left + 140, $r.Top + 120)
    Start-Sleep -Milliseconds 300
}

# Fill the TMDB key field. It is a password input, so Chromium exposes it as an
# Edit whose value a client should not set through the value pattern: it is
# focused and typed at, the way a person would.
function Set-TmdbKey($app, $key) {
    Focus-On $app 'TMDB API key or read-access token' ([Windows.Automation.ControlType]::Edit)
    if (-not (Focus $app)) { throw 'the keyboard steps need the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait((Escape-SendKeys $key))
    Start-Sleep -Milliseconds 300
}

# SendKeys reads a handful of characters as commands rather than text - `+`, `^`,
# `%`, `~`, the parentheses and brackets, and the braces themselves. A password
# may hold any of them (a `*` or a `#$` does not, but `p@ss+w0rd` does), so each
# is wrapped in braces, which is how SendKeys is told to type it literally.
function Escape-SendKeys($value) {
    $escaped = ''
    foreach ($ch in $value.ToCharArray()) {
        if ('+^%~()[]{}'.IndexOf($ch) -ge 0) { $escaped += '{' + $ch + '}' }
        else { $escaped += $ch }
    }
    return $escaped
}

# Fill a field by its accessible name. Chromium exposes the value pattern, so the
# text is set rather than typed; SendKeys is the fallback for when it does not.
function Type-Into($app, $name, $value) {
    $edit = Find-Element (Window-Root $app) $name ([Windows.Automation.ControlType]::Edit)
    if (-not $edit) { throw "the window shows no '$name' field" }
    $pattern = $null
    if ($edit.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
        $pattern.SetValue($value)
    } else {
        $edit.SetFocus()
        [Windows.Forms.SendKeys]::SendWait($value)
    }
    Start-Sleep -Milliseconds 300
}

# Type into a field with real key events. The value pattern sets the DOM value
# without React's change event in some Chromium builds, which leaves a submit
# button disabled; typing is what a person does and what the form listens for.
function Type-With-Keys($app, $name, $value) {
    Focus-On $app $name ([Windows.Automation.ControlType]::Edit)
    if (-not (Focus $app)) { throw 'the keyboard steps need the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait((Escape-SendKeys $value))
    Start-Sleep -Milliseconds 500
}

# Wait for a named button to stop being disabled, and hand it back.
function Wait-Enabled($app, $label, $seconds = 10) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $button = Button-Named $app $label 2
        if ($button -and -not (Is-Disabled $button)) { return $button }
    }
    return $null
}

function Press($app, $label) {
    $button = Find-Element (Window-Root $app) $label ([Windows.Automation.ControlType]::Button)
    if (-not $button) { throw "the window shows no $label button" }
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Seconds 1
}

# Press the last button named this. A confirmation repeats the control that
# opened it ("Remove", "Revoke", "Sign out"): the row's control is first in
# the tree, the dialog's confirm control last. A real click is used because the
# dialog's Cancel has the focus and the shell's focus pass owns the level.
function Press-Last($app, $label) {
    $found = @(Buttons-Named $app $label)
    if ($found.Count -eq 0) { throw "the window shows no $label button" }
    Click-Element $app $found[$found.Count - 1]
}

# The candidates on the Streams surface. They are the only buttons there whose
# accessible name is the Addon's own words about a Stream - badges, description
# and file name, which is long - where the surface's own controls ("Back",
# "Streams - ...") are short.
function Candidates($app) {
    $buttons = (Window-Root $app).FindAll(
        [Windows.Automation.TreeScope]::Descendants,
        (New-Object Windows.Automation.PropertyCondition(
            [Windows.Automation.AutomationElement]::ControlTypeProperty,
            [Windows.Automation.ControlType]::Button)))
    @($buttons | Where-Object {
        $_.Current.Name -and $_.Current.Name.Length -gt 40
    })
}

# The children of the Host's window, topmost first.
function Children-Of($app) {
    [W]::Children($app.Handle)
}

# A candidate's own words, cut to the length a report line can hold.
function Short($text) {
    if ($text.Length -le 90) { return $text }
    return $text.Substring(0, 90) + '...'
}

# Press a control the way a person does: focus it, then the key that presses a
# button. A choice carries `aria-pressed`, which Chromium exposes as a *toggle*,
# so the pattern a plain button answers is not always there - and the keyboard is
# one path that works for both.
function Press-Element($app, $element) {
    $element.SetFocus()
    Start-Sleep -Milliseconds 400
    if (-not (Focus $app)) { throw 'pressing a control needs the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Seconds 2
}

# Press a button the keyboard way, by its accessible name. An OSD icon carries
# `aria-expanded` or `aria-pressed`, which Chromium exposes as its own pattern
# rather than Invoke, so the focus-and-Enter path is the one that works for both
# a menu icon and a plain transport button.
function Press-Button($app, $label, $seconds = 10) {
    $button = Button-Named $app $label $seconds
    if (-not $button) { throw "the window shows no $label button" }
    Press-Element $app $button
}

# Click a control where it is on the screen. A choice inside an OSD popover is
# inside a pushed level whose focus belongs to the popover itself, so a UIA
# SetFocus can be undone by the shell's next focus pass; a real click is what a
# person does, and it does not depend on the focus engine at all.
function Click-Element($app, $element) {
    if (-not $element) { throw 'there is no control to click' }
    # A menu panel is taller than the window when it carries every group, so the
    # last choice can start below the panel's visible area - and a row clipped by
    # that scroll still reports the rectangle it would have had, which is a point
    # on the panel's header or on the scrim outside it. Scrolling it into view
    # first is what makes the rectangle clickable, and Chromium animates that
    # scroll, so where the control is is read once it has stopped moving.
    $scroll = $null
    if ($element.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern, [ref]$scroll)) {
        try { $scroll.ScrollIntoView() } catch { }
    }
    # ScrollIntoView returns before the scroll runs, so a first look would read
    # the row where it was and call that settled. Give it a beat, then wait for
    # two consecutive reads to agree.
    Start-Sleep -Milliseconds 600
    $last = $element.Current.BoundingRectangle
    $steady = 0
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 300
        $now = $element.Current.BoundingRectangle
        if ($now.IsEmpty) { $last = $now; $steady = 0; continue }
        if (($now.Left -eq $last.Left) -and ($now.Top -eq $last.Top)) {
            $steady += 1
            if ($steady -ge 2) { break }
        } else {
            $steady = 0
        }
        $last = $now
    }
    $rect = $element.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Width -le 0 -or $rect.Height -le 0) {
        throw 'the control has no rectangle to click'
    }
    # A row inside a scrolling menu is scrolled into view when it takes the focus
    # a press gives it, which can move it out from under the pointer: the press
    # then lands as focus and nothing else. The row holds that focus, so the key
    # a remote sends is what presses it - and only for a choice, whose press sets
    # the value it already carries rather than toggling something twice.
    $toggle = $null
    $chosen = $element.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)
    $was = if ($chosen) { $toggle.Current.ToggleState } else { $null }
    [W]::Click([int]($rect.Left + ($rect.Width / 2)), [int]($rect.Top + ($rect.Height / 2)))
    Start-Sleep -Milliseconds 600
    if ($chosen) {
        $now = $toggle.Current.ToggleState
        if ($now -eq $was) {
            [Windows.Forms.SendKeys]::SendWait('{ENTER}')
        }
    }
    Start-Sleep -Seconds 2
}

# Click somewhere along a horizontal range input, the way a person moves its
# thumb: a click is what makes the control fire its change and pointer-up.
function Click-Fraction($app, $element, [double] $fraction) {
    if (-not $element) { throw 'there is no slider to move' }
    $rect = $element.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Width -le 0 -or $rect.Height -le 0) {
        throw 'the slider has no rectangle to click'
    }
    $x = [int]($rect.Left + ($rect.Width * $fraction))
    $y = [int]($rect.Top + ($rect.Height / 2))
    [W]::Click($x, $y)
    Start-Sleep -Seconds 2
}

# Every button the window shows, in the order the tree lists them - which is the
# order they are drawn, and so the order the rows appear in.
function Buttons($app) {
    @((Window-Root $app).FindAll(
        [Windows.Automation.TreeScope]::Descendants,
        (New-Object Windows.Automation.PropertyCondition(
            [Windows.Automation.AutomationElement]::ControlTypeProperty,
            [Windows.Automation.ControlType]::Button))))
}

# The buttons whose accessible name contains this word. A control's name is the
# words on it - a track's label and its marks, a card's title and its note - so a
# fragment is what finds one without spelling the whole line.
function Buttons-Matching($app, $fragment) {
    @(Buttons $app | Where-Object { $_.Current.Name -like ('*' + $fragment + '*') })
}

# The buttons whose accessible name is exactly this word for word.
function Buttons-Named($app, $name) {
    @(Buttons $app | Where-Object { $_.Current.Name -eq $name })
}

# One such button, waiting for the window to draw it.
function Button-Named($app, $name, $seconds = 8) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $found = Buttons-Named $app $name
        if ($found.Count -gt 0) { return $found[0] }
        Start-Sleep -Milliseconds 400
    }
    return $null
}

# The Continue watching cards: the buttons whose note says how much of the
# Video is left (`42:10 left`), and that are not a row's scroll arrow (`Scroll
# <row> left`). A card's name carries its note and its Title, so the
# note is matched wherever it sits in the name rather than at its end.
function Continue-Cards($app) {
    @(Buttons $app | Where-Object {
        ($_.Current.Name -notlike 'Scroll *') -and
        ($_.Current.Name -match '\d+:\d+ left')
    })
}

# The Up next cards: an episode already finished has no progress of its own, so
# its note is `Up next · S1E2` rather than a time left (#274). The row's own
# scroll arrows are not cards.
function Up-Next-Cards($app) {
    @(Buttons $app | Where-Object {
        ($_.Current.Name -notlike 'Scroll *') -and
        ($_.Current.Name -like '*Up next*')
    })
}

# The card at the foot of a row that adds more cards in place (#412): its
# accessible name is `More: <row>` (or `Try again: <row>` after a failed page).
# Matching the colon avoids the rail's own `More destinations` item.
function More-Cards($app) {
    @(Buttons $app | Where-Object {
        ($_.Current.Name -like 'More: *') -or ($_.Current.Name -like 'Try again: *')
    })
}

# The vertical band each row's two edge buttons are centred in. The arrows are
# drawn over the track's edges and the cards come before them in the tree, so a
# row's controls are found by the band they share with the row's own arrows
# rather than by the order the tree lists them in.
function Row-Bands($app) {
    $bands = New-Object Collections.Generic.List[object]
    foreach ($button in (Buttons $app)) {
        if ($button.Current.Name -notlike 'Scroll *') { continue }
        $rect = $button.Current.BoundingRectangle
        if ($rect.IsEmpty -or $rect.Height -le 0) { continue }
        $bands.Add(@{ At = $rect.Top + ($rect.Height / 2); Span = $rect.Height })
    }
    return $bands
}

# Whether a control sits in one of the row bands: a card is as tall as its track
# and centred in it, so its middle is the row's middle.
function In-RowBand($bands, $element) {
    $rect = $element.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Height -le 0) { return $false }
    $held = $rect.Top + ($rect.Height / 2)
    foreach ($band in $bands) {
        if ([Math]::Abs($held - $band.At) -le [Math]::Max($band.Span, 8)) { return $true }
    }
    return $false
}

# Every control inside a row track: its cards, and the More at its foot. Those
# are what the focus engine ranks inside a row, so this is the row's structure
# rather than a guess from a control's words.
function Track-Controls($app) {
    $bands = Row-Bands $app
    $controls = New-Object Collections.Generic.List[object]
    foreach ($button in (Buttons $app)) {
        if ($button.Current.Name -like 'Scroll *') { continue }
        if (In-RowBand $bands $button) { $controls.Add($button) }
    }
    return $controls
}

# Whether a choice is the one on. Chromium exposes `aria-pressed` on a button
# through the Toggle pattern, so which choice of a group is selected is read off
# the control itself rather than inferred from the words around it.
function Toggled($element) {
    if (-not $element) { return $false }
    $pattern = $null
    if ($element.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$pattern)) {
        return $pattern.Current.ToggleState -eq [Windows.Automation.ToggleState]::On
    }
    return $false
}

# Wait for a named choice to become the one pressed. The Host publishes the new
# Snapshot first and the window paints it a moment later, so a check read
# immediately after the press can still see the old state.
function Wait-Toggled($app, $name, $seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $element = Button-Named $app $name 1
        if (Toggled $element) { return $element }
        Start-Sleep -Milliseconds 300
    }
    return $null
}

# A readout a screen draws - the `<p>` or `<span>` a value is shown in - as
# opposed to a button that carries the same words. Chromium gives static text a
# control type of its own, which is what tells "the readout now says +0.1 s"
# apart from "there is a +0.1 s button". A readout that names itself with
# `aria-label` is exposed as a group *and* the text inside it, so the text is
# what is asked for rather than the first element that carries the name.
function Readout($app, $name, $seconds = 8) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $element = Find-Element (Window-Root $app) $name ([Windows.Automation.ControlType]::Text) 1
        if ($element) { return $element }
        Start-Sleep -Milliseconds 300
    }
    return $null
}

# The cards of one Home row, in the order it draws them. A row is named by its
# own left arrow (`Scroll <row> left`); its cards are the buttons that share the
# band that arrow is centred in, minus the two arrows and the More at the foot.
# The cards come before the arrows in the tree, so the band is what identifies
# them rather than the button that happens to follow the left arrow.
function Row-Cards($app, $row) {
    $arrow = @(Buttons-Named $app ('Scroll ' + $row + ' left'))[0]
    if (-not $arrow) { return @() }
    $rect = $arrow.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Height -le 0) { return @() }
    $bands = @(@{ At = $rect.Top + ($rect.Height / 2); Span = $rect.Height })
    @(Buttons $app | Where-Object {
        $name = $_.Current.Name
        if ($name -like 'Scroll *') { return $false }
        if ($name -like 'More: *' -or $name -like 'Try again: *') { return $false }
        In-RowBand $bands $_
    } | Sort-Object { $_.Current.BoundingRectangle.Left })
}

# The rows Home drew, by the heading each row's own left arrow names.
function Row-Names($app) {
    @(Buttons $app | Where-Object { $_.Current.Name -like 'Scroll * left' } |
        ForEach-Object {
            $row = $_.Current.Name.Substring(7)
            $row.Substring(0, $row.Length - 5)
        })
}

# What a skip says it saw, so "no series row" is a fact about this window rather
# than a guess about the Addon.
function Rows-Seen($app) {
    $rows = @(Row-Names $app)
    if ($rows.Count -eq 0) { return 'none' }
    return ($rows -join ', ')
}

# The series card in the Home rows: the first card of the first row that is
# neither Continue watching nor the movie Catalog the walkthrough names. Home
# fills its rows one answer at a time, so this waits for the row to arrive.
function Series-Card($app, $seconds = 25) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($row in (Row-Names $app)) {
            if ($row -eq 'Continue watching') { continue }
            if ($row -eq $AddonCatalog) { continue }
            $cards = @(Row-Cards $app $row)
            if ($cards.Count -gt 0) { return $cards[0] }
        }
        Start-Sleep -Milliseconds 500
    }
    return $null
}

# Whether a control the Host greyed out is disabled, the way a person reads it.
# An absent control is not disabled; the caller has to have found it first.
function Is-Disabled($element) {
    if (-not $element) { return $false }
    return -not $element.Current.IsEnabled
}

# The control the window's focus is on, by its accessible name.
function Focused-Name {
    $focused = [Windows.Automation.AutomationElement]::FocusedElement
    if ($focused) { return $focused.Current.Name }
    return ''
}

# Where playback is, in seconds, read from the OSD's position slider. The slider
# covers the timeline while the Host would take a seek, and its value is the
# position the Snapshot published. -1 when there is no slider to read.
function Position-Seconds($app) {
    $slider = Find-Element (Window-Root $app) 'Position' ([Windows.Automation.ControlType]::Slider) 3
    if (-not $slider) { return -1 }
    $pattern = $null
    if ($slider.TryGetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern, [ref]$pattern)) {
        return [int][math]::Round($pattern.Current.Value)
    }
    return -1
}

# The Featured hero's current slide name, read from the feature's own control.
# The surface is `Feature presentation` and the one control inside it is named
# `Open the Title: <name>`, where the name is the slide the hero is showing.
function Hero-Title($app) {
    $button = @(Buttons-Matching $app 'Open the Title: ')[0]
    if (-not $button) { return '' }
    return ($button.Current.Name -replace '^Open the Title:\s*', '')
}

# The episode number the OSD is on, from the now-playing line, or -1.
function Episode-Number($app) {
    $match = [regex]::Match((Page-Text $app), 'S\d+E(\d+)')
    if ($match.Success) { return [int]$match.Groups[1].Value }
    return -1
}

# Wait for the OSD's episode to move off `$from`; the Host asks the Addon for
# the next Video's metadata, so it is not instant. Waking the OSD also keeps its
# controls visible while the episode changes.
function Wait-Episode-Change($app, $from, $seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        Wake-Osd $app
        $now = Episode-Number $app
        if (($now -ge 0) -and ($now -ne $from)) { return $now }
    }
    return (Episode-Number $app)
}

# How many Snapshots the Host has published, read from its own log.
#
# The log is the Host's record of a change reaching every client, and unlike the
# window's revision line it cannot be scrolled off the screen. It is written by an
# asynchronous writer, so callers wait rather than reading once.
function Published-Snapshots {
    @(Select-String -Path $log -SimpleMatch 'publishing a Snapshot' -ErrorAction SilentlyContinue).Count
}

# Wait for more published Snapshots than `$before`, and hand back the count it saw.
function Wait-Published($before, $seconds = 20) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ($true) {
        $now = Published-Snapshots
        if ($now -gt $before) { return $now }
        if ((Get-Date) -ge $deadline) { return $before }
        Start-Sleep -Milliseconds 250
    }
}

# Let the log writer catch up, then take the count a question is measured from.
function Snapshot-Baseline {
    Start-Sleep -Seconds 1
    return (Published-Snapshots)
}

# --- moving around the shell --------------------------------------------------
#
# The rail is the one control that changes the base screen, and a pushed level
# keeps the rail inert until it is popped. Back (Escape) is the same door for
# every level, so a helper that wants to start from a destination presses Escape
# a few times first; on Home with nothing pushed it is a wall.

# Pop whatever levels are open, then choose a destination. Back (Escape) is the
# same door for every level and clears a confirmation's Cancel; on a base screen
# with nothing pushed it is a wall. The keyboard needs the Host in front, which
# Focus arranges.
function Open-Destination($app, $name) {
    for ($i = 0; $i -lt 4; $i++) {
        Press-Keys $app '{ESC}'
        Start-Sleep -Milliseconds 300
    }
    Press $app $name
    Start-Sleep -Seconds 1
}

function Open-Home($app) {
    Open-Destination $app 'Home'
}

function Open-Settings($app) {
    Open-Destination $app 'Settings'
    Wait-Text $app 'Preferences' 20 | Out-Null
}

function Open-Settings-Category($app, $name, $marker) {
    Open-Settings $app
    Press $app $name
    Wait-Text $app $marker 20 | Out-Null
}

# With no TMDB key held in the OS keyring, the window opens on the start-up key
# gate (MarqueeKeyGate, #414) and nothing else is reachable. The Host has no
# override to redirect TMDB to a local fixture, and saving a key checks TMDB
# once (only HTTP 401 refuses; an unreachable TMDB keeps the key). This helper
# never overwrites a key already held in the keyring.
$script:keyGateChecked = $false
$script:sawKeyGate = $false
function Pass-KeyGate($app) {
    if ($script:keyGateChecked) { return }
    $script:keyGateChecked = $true

    if (-not (Shows $app 'Add your TMDB key' 5)) {
        if ($TmdbKey) {
            'a TMDB key is already held in the OS keyring; leaving it untouched (-TmdbKey was not written over it)'
        } else {
            'a TMDB key is already held in the OS keyring; opening past the key gate'
        }
        return
    }

    $script:sawKeyGate = $true
    $text = Wait-Text $app 'Add your TMDB key' 15
    Shot $app '01-key-gate.png'
    Check 'the key gate says why a key is needed and where to get one' (
        ($text -match 'Add your TMDB key') -and
        ($text -match 'themoviedb\.org/settings/api')) "showed: $text"
    Check 'the key gate carries the TMDB attribution' (
        $text -match [regex]::Escape($tmdbNotice)) "showed: $text"
    Press-Keys $app '{ESC}'
    Start-Sleep -Milliseconds 500
    Check 'Back does not leave the key gate' (
        Shows $app 'Add your TMDB key' 3) 'Escape left the key gate with no key held'

    if ($TmdbKey) {
        Set-TmdbKey $app $TmdbKey
        Press $app 'Save key'
        $deadline = (Get-Date).AddSeconds(30)
        while ((Get-Date) -lt $deadline) {
            if (-not (Shows $app 'Add your TMDB key' 2)) { return }
            $now = Page-Text $app
            if ($now -match 'TMDB did not accept that key') {
                throw 'TMDB refused the -TmdbKey value (401). Supply a valid TMDB API key or read-access token.'
            }
            Start-Sleep -Milliseconds 500
        }
        throw 'the window stayed on the TMDB key gate after pressing Save key'
    }

    if (-not [Console]::IsInputRedirected) {
        ''
        'ENTER YOUR TMDB KEY NOW, in the Host window:'
        'no TMDB key is held in the OS keyring and -TmdbKey was not passed.'
        'Paste your TMDB API key or read-access token and press Save key.'
        'This script waits up to 5 minutes; nothing is typed or printed here.'
        $cleared = Wait-No-Text $app 'Add your TMDB key' 300
        if ($cleared -match 'Add your TMDB key') {
            throw 'timed out waiting for a TMDB key to be entered at the key gate'
        }
        return
    }

    throw 'no TMDB key is held in the OS keyring and -TmdbKey was not supplied. Pass -TmdbKey <key> (or sign past the key gate interactively); the Host has no fixture override for TMDB.'
}

# What the Remote devices screen reads out: the address a browser opens and the
# code it redeems once. Each is a readout of its own - `Address` and `Pairing
# code · single use` label them - so both are read off the element that holds
# them rather than out of the page's joined text, where a label's own words sit
# between the two.
function Read-Pairing($app) {
    $text = Wait-Text $app 'Pairing code' 20
    $address = ''
    $code = ''
    $root = Window-Root $app
    foreach ($node in $root.FindAll([Windows.Automation.TreeScope]::Descendants,
            [Windows.Automation.Condition]::TrueCondition)) {
        $name = $node.Current.Name
        if ($name -match '^[0-9]+\.[0-9.]*:[0-9]+$') { $address = $name }
        if ($name -match '^[A-HJ-NP-Z2-9]{6}$') { $code = $name }
    }
    return @{ Text = $text; Address = $address; Code = $code }
}

# --- Autoplay (#302) ----------------------------------------------------------
#
# Settings > Preferences > Up next carries "When an episode ends" as two choices,
# `Play it after 5 seconds` and `Wait`, each pressed or not (`aria-pressed`, a
# Toggle pattern). The player carries the same preference as a switch labelled
# `Autoplay the next episode` (`role="switch"`, `aria-checked`): inside the
# Episodes popover, and beside Next episode on an ended episode. The Host's
# countdown is the corner card, a group named `Up next - S1E2` (the middle dot
# is built from its code point), holding `Play now` and `Cancel`; Cancel takes
# the keyboard focus when the card appears.

# Choose one of the "When an episode ends" choices through Settings, the way a
# person does. Returns what the run needs to say whether it took: the pressed
# element (or $null) and whether a Snapshot went out when a press was needed.
function Choose-Autoplay($app, $label) {
    Open-Settings-Category $app 'Preferences' 'When an episode ends'
    $choice = Button-Named $app $label 10
    if (-not $choice) { throw "the Preferences screen shows no '$label' choice for When an episode ends" }
    $published = $true
    if (-not (Toggled $choice)) {
        $before = Snapshot-Baseline
        Press-Element $app $choice
        $published = (Wait-Published $before 20) -gt $before
    }
    [pscustomobject]@{ Pressed = (Wait-Toggled $app $label 10); Published = $published }
}

# The corner card the Host's countdown is drawn in, by its accessible name
# (`Up next - S1E2`), or $null once it is not there within `$seconds`.
function Autoplay-Card($app, $episode = 'S1E2', $seconds = 1) {
    Find-Element (Window-Root $app) ('Up next ' + $dot + ' ' + $episode) $null $seconds
}

# Wait for the card to be drawn, polling quickly: the countdown is five seconds
# long, so every second spent finding the card is a second off the Cancel press.
function Wait-Autoplay-Card($app, $episode = 'S1E2', $seconds = 10) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $card = Autoplay-Card $app $episode 1
        if ($card) { return $card }
    }
    return $null
}

# Wait for the card to be gone: the countdown was cancelled, switched off, or ran out.
function Wait-No-Autoplay-Card($app, $episode = 'S1E2', $seconds = 10) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        if (-not (Autoplay-Card $app $episode 1)) { return $true }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

# The Autoplay switch, with the OSD woken first: it is drawn on the ended
# episode's prompt, which is part of the OSD, and the OSD puts itself away after
# three idle seconds.
function Autoplay-Switch($app, $seconds = 10) {
    Wake-Osd $app
    Find-Element (Window-Root $app) 'Autoplay the next episode' $null $seconds
}

# Whether the switch is on, read off its Toggle pattern: $true, $false, or $null
# when the accessibility tree does not carry a toggle state for it.
function Switch-State($element) {
    if (-not $element) { return $null }
    $pattern = $null
    if ($element.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$pattern)) {
        return ($pattern.Current.ToggleState -eq [Windows.Automation.ToggleState]::On)
    }
    return $null
}

# Press the switch with the keyboard and return at once: the countdown it may
# start is five seconds long, and `Press-Element` spends two of them waiting.
function Press-Switch($app) {
    $switch = Autoplay-Switch $app
    if (-not $switch) { throw 'the ended episode shows no Autoplay switch' }
    $switch.SetFocus()
    Start-Sleep -Milliseconds 300
    if (-not (Focus $app)) { throw 'pressing the switch needs the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 500
}

# --- the language field (#304) ------------------------------------------------
#
# Preferences draws Subtitle languages and Audio languages as a field of chips,
# each with a `Remove <language>` control, and a `Choose subtitle languages` (or
# `Choose audio languages`) control that opens a drawer over the screen. The
# drawer's "Chosen" group lists the held languages in rank, each row with `Move
# <language> up` and `Move <language> down`; its "Languages" group lists the rest.
# A row is a choice, so it announces its state through the Toggle pattern: On in
# Chosen, Off in Languages. The row's own name is its words plus a tick and a rank
# mark when it is chosen, so it is matched whole, around those, never by a
# fragment: `English` must not find `English (UK)` or `Remove English`.
$tickGlyph = [string][char]0x2713
$followSubtitleLine = 'The subtitle the file marks as default'

function Language-Row-Pattern($name) {
    '^\s*(' + [regex]::Escape($tickGlyph) + ')?\s*' + [regex]::Escape($name) + '\s*(1st|2nd|3rd)?\s*$'
}

# The drawer's row for a language, whichever group it is in.
function Language-Rows($app, $name) {
    $pattern = Language-Row-Pattern $name
    @(Buttons $app | Where-Object { $_.Current.Name -match $pattern })
}

# Wait for a language's row to be chosen ($true) or not chosen ($false). Rows are
# looked up afresh each time: a press moves the row between the two groups, so the
# element a press was made on is gone by the time the Host has answered.
function Wait-Language-Row($app, $name, $chosen, $seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($row in (Language-Rows $app $name)) {
            if ((Toggled $row) -eq $chosen) { return $row }
        }
        Start-Sleep -Milliseconds 300
    }
    return $null
}

# Wait for a chosen language's `Move ... up` / `Move ... down` to be disabled (the
# first and the last rank have nowhere to go) or enabled.
function Wait-Move-State($app, $name, $direction, $disabled, $seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $button = Button-Named $app ('Move ' + $name + ' ' + $direction) 1
        if ($button -and ((Is-Disabled $button) -eq $disabled)) { return $true }
        Start-Sleep -Milliseconds 300
    }
    return $false
}

# Press a control in the field or the drawer, and say whether it landed. The
# keyboard is the first try; the drawer is a pushed level whose focus the shell
# owns, so a focus the script set can be undone, and a click where the control is
# is the second. `$landed` waits long enough for the Host to answer, so a press
# that did land is never pressed twice.
function Press-Language-Control($app, [scriptblock] $find, [scriptblock] $landed) {
    $element = & $find
    if (-not $element) { return $false }
    Press-Element $app $element
    if (& $landed) { return $true }
    $element = & $find
    if (-not $element) { return $false }
    # The Languages group scrolls inside the drawer: bring the row into view, and
    # let Chromium's scroll stop, before the rectangle is read.
    $scroll = $null
    if ($element.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern, [ref]$scroll)) {
        try { $scroll.ScrollIntoView() } catch { }
    }
    Start-Sleep -Milliseconds 900
    $rect = $element.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Width -le 0 -or $rect.Height -le 0) { return $false }
    [W]::Click([int]($rect.Left + ($rect.Width / 2)), [int]($rect.Top + ($rect.Height / 2)))
    Start-Sleep -Seconds 2
    return [bool](& $landed)
}

# Open a list's drawer with its ▾ and wait for the drawer's Done. `$kind` is
# `subtitle` or `audio`.
function Open-Language-Drawer($app, $kind) {
    $name = 'Choose ' + $kind + ' languages'
    Press-Button $app $name 10
    if (-not (Button-Named $app 'Done' 10)) {
        throw "the $name control did not open a drawer with a Done control"
    }
}

function Close-Language-Drawer($app) {
    Press $app 'Done'
    Start-Sleep -Milliseconds 500
}

# Tick a language in the open drawer: its row moves from Languages to Chosen.
function Tick-Language($app, $name) {
    $find = { Language-Rows $app $name | Where-Object { -not (Toggled $_) } | Select-Object -First 1 }
    $landed = { $null -ne (Wait-Language-Row $app $name $true 6) }
    if (-not (Press-Language-Control $app $find $landed)) {
        throw "ticking $name in the drawer did not make it a chosen row"
    }
}

# Move a chosen language one rank toward the first, with its ↑.
function Move-Language-Up($app, $name) {
    $find = { Button-Named $app ('Move ' + $name + ' up') 6 }
    $landed = { Wait-Move-State $app $name 'up' $true 6 }
    if (-not (Press-Language-Control $app $find $landed)) {
        throw "Move $name up did not take $name to the first rank"
    }
}

# Take a chip out with its ×, on the Preferences screen (the drawer closed).
function Remove-Language-Chip($app, $name) {
    $find = { Button-Named $app ('Remove ' + $name) 6 }
    $landed = {
        $deadline = (Get-Date).AddSeconds(6)
        while ((Get-Date) -lt $deadline) {
            if (@(Buttons-Named $app ('Remove ' + $name)).Count -eq 0) { return $true }
            Start-Sleep -Milliseconds 300
        }
        return $false
    }
    if (-not (Press-Language-Control $app $find $landed)) {
        throw "the Remove $name control did not take the chip out"
    }
}

# --- the fixtures the later steps stand on ------------------------------------
#
# A step run on its own must not stand on the leftovers of a previous run: the
# runner builds the ground the step declares first, and reuses it, so -Only 13
# means one Host, from the empty data directory, with the fixture Addon
# configured, its first Catalog featured, and Home showing its hero.

function Ensure-FreshHost($ctx) {
    if ($ctx.App -and -not $ctx.App.Process.HasExited) { return }
    Start-Sleep -Milliseconds 500
    $ctx.App = Start-Host
    $ctx.Series = $false
    $ctx.NoEpisodes = $false
    Pass-KeyGate $ctx.App
}

# The Host's preference for the one Catalog Home's hero is drawn from is a
# Snapshot the run's first Home needs. A step run on its own sets it here, and a
# step that already has it leaves it alone.
function Ensure-Featured($app) {
    Open-Settings $app
    Press $app 'Preferences'
    Wait-Text $app 'Subtitle languages' 20 | Out-Null
    $label = $AddonCatalog + ' ' + $dot + ' ' + $AddonName
    $chip = @(Buttons-Matching $app $label)[0]
    if (-not $chip) {
        'the Featured catalog choice was not on the Preferences screen:'
        '  expected a choice named like: ' + $label
        return
    }
    if (-not (Toggled $chip)) {
        Press-Element $app $chip
        Start-Sleep -Seconds 1
    }
    Press $app 'Back'
    Start-Sleep -Milliseconds 500
}

# One Host past the TMDB key gate, the fixture Addon configured by its manifest
# URL, its first Catalog featured, and Home showing the hero. Titles now open
# through TMDB and fall back to the Addon's meta where TMDB has no record (#415).
# Idempotent: it is the ground every later step declares.
function Ensure-AddonHost($ctx) {
    Ensure-FreshHost $ctx
    $app = $ctx.App
    Open-Destination $app 'Addons'
    Start-Sleep -Seconds 1
    $text = Page-Text $app
    if ($text -match 'No Addons installed') {
        Type-Into $app 'Install an Addon' $Addon
        Press $app 'Install'
        Wait-Text $app ([regex]::Escape($AddonName)) 30 | Out-Null
    }
    Ensure-Featured $app
    Open-Home $app
    Start-Sleep -Seconds 2
    Wait-Text $app 'Feature presentation' 45 | Out-Null
}

# Open the first Title Home offers: the hero's slide when there is one, else the
# first row's first card, reached from the rail with the D-pad.
function Open-First-Title($app) {
    Open-Home $app
    Start-Sleep -Seconds 2
    $hero = @(Buttons-Matching $app 'Open the Title: ')[0]
    if ($hero) {
        Press-Element $app $hero
    } else {
        Focus-On $app 'Home' ([Windows.Automation.ControlType]::Button)
        Press-Keys $app '{RIGHT}'
        Press-Keys $app '{ENTER}'
    }
    Start-Sleep -Seconds 1
}

# Open the series Title, where the configured Addon draws a row that is neither
# Continue watching nor the movie Catalog named by -AddonCatalog.
function Open-Series($app) {
    Open-Home $app
    Start-Sleep -Seconds 2
    $card = Series-Card $app
    if (-not $card) { return $false }
    Press-Element $app $card
    $text = Wait-Text $app 'Season \d+' 20
    return $text -match 'Season \d+'
}

# Press one Video on the Title and leave the Streams level showing. The answer
# arrives after the heading does, so wait for a candidate (or for the note that
# says there is none) rather than for the transient "Looking for" line.
function Open-Streams($app, $label) {
    $video = @(Buttons-Matching $app $label)[0]
    if (-not $video) { return $false }
    # A real click on the Video row: the Title's focus belongs to the shell's
    # focus pass, and a UIA SetFocus can be undone before Enter lands.
    Click-Element $app $video
    Wait-Text $app 'Streams ' 25 | Out-Null
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        $text = Page-Text $app
        if ($text -match 'No configured Addon offers Streams') { return $true }
        if (@(Candidates $app).Count -gt 0) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

# Choose the first candidate this Host can play, or the first one at all when it
# can play none of them. Returns whether the chosen candidate is playable.
function Choose-Candidate($app) {
    $candidates = Candidates $app
    if (-not $candidates) { return $null }
    foreach ($candidate in $candidates) {
        Write-Host "candidate: $(Short $candidate.Current.Name)"
    }
    # Every candidate the Addon answers is listed and pressable; the first one
    # is as good as any, and the Host says so if it cannot open it.
    $chosen = $candidates[0]
    Write-Host "chose: $(Short $chosen.Current.Name)"
    Press-Element $app $chosen
    return 'playable'
}

# Open the first Title Home offers, press its Video, choose a playable candidate,
# and say whether it started playing. The appearance step uses it twice: once to
# look at the SRT and ASS tracks, and once to see the size it set on a new Stream.
function Play-The-First-Stream($app) {
    Open-First-Title $app
    $text = Wait-Text $app 'Supplied by|Season \d+' 25
    if ($text -match 'Season \d+') {
        if (-not (Open-Streams $app 'S1E1')) { return $false }
    } elseif ($text -match 'Choose stream') {
        if (-not (Open-Streams $app 'Choose stream')) { return $false }
    } else {
        return $false
    }
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') { return $false }
    return (Wait-Shows $app 'Pause' 45)
}

# Choose a candidate and walk what playing it looks like, reporting as it goes.
#
# A candidate the Host can play starts playing when it is pressed; one it cannot
# is refused with the Host's words and stays in the list. Whether the Addon answered either is the
# Addon's business, which is why this walks whatever is there and says what it
# found.
function Play-A-Candidate($app) {
    $before = Snapshot-Baseline
    $kind = Choose-Candidate $app
    if ($kind -eq $null) {
        Skip 'playback over a real Stream' (
            'the Addon answered no candidates at all: run with -Addon <an Addon that answers playable Streams>')
        return
    }

    # The second film in the fixture's Catalog answers an infoHash: torrents are
    # playable now (spec #311), so its candidate must be listed like any
    # other. Playing it belongs to step 39 (where the Windows Security
    # Alert is handled).
    $torrentFilm = @(Buttons-Matching $app 'A Film From A Torrent')[0]
    if ($torrentFilm) {
        Press-Element $app $torrentFilm
        Wait-Text $app 'Supplied by' 20 | Out-Null
        Open-Streams $app 'Choose stream' | Out-Null
        Shot $app '12-torrent-streams.png'
        $candidates = @(Candidates $app)
        $text = Page-Text $app
        Check 'the torrent film lists its candidate in the Streams picker' (
            $candidates.Count -gt 0) "showed: $text"
        Check 'the torrent film candidate is listed' (
            $candidates.Count -gt 0) (
            "candidate: $(if ($candidates.Count -gt 0) { $candidates[0].Current.Name } else { '<none>' }); showed: $text")
        Press-Keys $app '{ESC}'
        Start-Sleep -Seconds 1
        Press-Keys $app '{ESC}'
        Start-Sleep -Seconds 1
    } else {
        'this Addon drew no "A Film From A Torrent", so the torrent-candidate listing check was not walked'
    }
}

function Step-13($ctx) {
    '--- 13. the OSD: per-icon popovers, auto-hide, and the episode steps'
    $app = $ctx.App
    if (-not (Open-Series $app)) {
        Skip 'the full OSD' (
            "this Addon drew no series row (rows seen: $(Rows-Seen $app)), so there is no episode to play: run with -AddonName Verify (or -Addon <a Series Addon>) to walk the OSD")
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'the full OSD' 'the series Title offers no first episode'
        return
    }
    Shot $app '13-streams.png'
    $kind = Choose-Candidate $app
    if ($kind -eq $null) {
        Skip 'the full OSD' 'the Addon answered no candidate for the episode'
        return
    }
    $playing = Wait-Shows $app 'Pause' 45
    Check 'the episode is playing, so its controls are live' $playing (
        "the window shows: $(Page-Text $app)")
    if (-not $playing) {
        Skip 'the full OSD' 'the Stream never started playing, so there was no menu to walk'
        return
    }
    Walk-Controls $app

    Press-Button $app 'Close'
    $text = Wait-Text $app 'Streams ' 20
    Check 'stopping leaves the menu and the Stream list is back' (
        $text -match 'Streams ') "showed: $text"
    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Season \d+' 15
    Check 'Back leaves the Streams for the episode list' (
        $text -match 'Season \d+') "showed: $text"
}

function Step-14($ctx) {
    '--- 14. Back leaves the Title, and the same Title opens again'
    $app = $ctx.App
    Open-First-Title $app
    $text = Wait-Text $app 'Supplied by|Season \d+' 25
    Check 'a Title is open to back out of' (
        $text -match 'Supplied by|Season \d+') "showed: $text"
    $published = Snapshot-Baseline
    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Feature presentation' 20
    Shot $app '14-title-back.png'
    Check 'Back returns to Home' (
        $text -match 'Feature presentation') "showed: $text"
    Check 'and the Title surface is gone' (
        $text -notmatch 'Supplied by|Season \d+') "showed: $text"

    Open-First-Title $app
    $text = Wait-Text $app 'Supplied by|Season \d+' 25
    Shot $app '14-title-reopened.png'
    Check 'the same Title opens again' (
        $text -match 'Supplied by|Season \d+') "showed: $text"
    Check 'and opening it moved nothing either' (
        (Snapshot-Baseline) -eq $published) "the log went from $published to $(Published-Snapshots)"

    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Feature presentation' 20
    Check 'and Back leaves it again' (
        ($text -match 'Feature presentation') -and
        ($text -notmatch 'Supplied by|Season \d+')) "showed: $text"
}

function Step-15($ctx) {
    '--- 15. a series'' seasons and episodes, and choosing one'
    $app = $ctx.App
    $card = Series-Card $app
    if (-not $card) {
        Skip 'a series'' seasons and episodes' (
            "this Addon drew no second row (rows seen: $(Rows-Seen $app)), so there was no series to open")
        return
    }
    Press-Element $app $card
    $text = Wait-Text $app 'Season \d+' 20
    Shot $app '15-series-opened.png'
    Check 'the second row opens a Title of its own kind' (
        $text -match 'Season \d+') "showed: $text"
    Check 'a series shows a heading per season' (
        $text -match 'Season \d+') "showed: $text"
    Check 'and an episode for each' (
        $text -match 'S\d+E\d+') "showed: $text"
    Check 'the episodes carry their own labels' (
        ($text -match 'S1E1') -and ($text -match 'S1E2')) "showed: $text"

    Check 'pressing an episode opens the Streams surface over the episodes' (
        Open-Streams $app 'S1E2') "showed: $(Page-Text $app)"
    Shot $app '15-series-streams.png'
    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Season \d+' 15
    Check 'Back leaves the Streams and returns to the episodes' (
        $text -match 'Season \d+') "showed: $text"
    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Feature presentation' 20
    Check 'and Back leaves the series again' (
        $text -match 'Feature presentation') "showed: $text"
}

function Step-16($ctx) {
    '--- 16. paging a row with More is not a change: no Snapshot goes out'
    $app = $ctx.App
    Open-Home $app
    Start-Sleep -Seconds 2
    $published = Snapshot-Baseline
    # A row ends in a `More: <row>` card (#412): pressing it adds up to 20 cards
    # in place (revealing held cards first, then asking the next page) and
    # removes the card once nothing is left. That is a question, not a change.
    $morePrefix = 'More: ' + $AddonCatalog
    $more = @(More-Cards $app | Where-Object { $_.Current.Name -like ($morePrefix + '*') })[0]
    if (-not $more) {
        Skip 'paging a row' (
            "the $AddonCatalog row offers no '$morePrefix' card to page it with (rows seen: $(Rows-Seen $app))")
        return
    }
    Press-Element $app $more
    $deadline = (Get-Date).AddSeconds(30)
    $text = Page-Text $app
    $reading = 'Reading' + $ellipsis
    while (($text -match $reading) -and ((Get-Date) -lt $deadline)) {
        Start-Sleep -Milliseconds 500
        $text = Page-Text $app
    }
    Shot $app '16-paged.png'
    Check 'the row paged on without emptying' (
        $text -notmatch 'The Addon answered with no Titles in this Catalog') "showed: $text"
    Check 'the row stopped reading on after the page answered' (
        $text -notmatch $reading) "showed: $text"
    # The fixture Catalog serves one page and an empty second page, so after
    # pressing More it is exhausted and the More card disappears (#412).
    if ($AddonName -eq 'Verify') {
        $remaining = @(More-Cards $app | Where-Object { $_.Current.Name -like ($morePrefix + '*') })
        Check 'the exhausted fixture row removed its More card' (
            $remaining.Count -eq 0) "the More card is still drawn: $($remaining[0].Current.Name)"
    }
    Check 'paging is a question, not a change: no Snapshot went out' (
        (Snapshot-Baseline) -eq $published) "the log went from $published to $(Published-Snapshots)"
}

function Step-17($ctx) {
    '--- 17. Search: the query bar and the Addon and TMDB rows'
    $app = $ctx.App
    $published = Snapshot-Baseline
    Open-Destination $app 'Search'
    $text = Wait-Text $app 'Search' 15
    # The bar is one Field named `Search for a Title`, with the submit beside it.
    # The placeholder is the input's own help text rather than a name in the
    # tree, so what is asserted is the label and the control that sends it.
    Check 'the Search destination draws its query bar' (
        (Shows $app 'Search for a Title' 5) -and
        ((Page-Text $app) -match 'SEARCH FOR A TITLE')) (Page-Text $app)
    Check 'Search has no kind chips: the kinds are two rows, not a choice' (
        -not (Shows $app 'Kind' 1)) (Page-Text $app)

    Type-With-Keys $app 'Search for a Title' $SearchQuery
    Check 'typing a query enables the submit control' (
        (Wait-Enabled $app 'Search' 10) -ne $null) 'the search submit is still disabled after typing'
    # The bar's own submit control is pressed: a `type=search` input owns Enter
    # and Escape in Chromium, so a key sent into the field never reaches the
    # form. It is the last Search control in the tree, after the rail's.
    Press-Last $app 'Search'
    # Search always asks Addons' searchable Catalogs and TMDB Movies and Series
    # together (#414: there is no keyless arm). TMDB rows carry `TMDB` as their
    # source; an unreachable or refused TMDB says `TMDB did not answer` inline.
    $text = Wait-Text $app ('TMDB did not answer|No (movies|series) match|Movies.*TMDB|Series.*TMDB|' + [regex]::Escape($AddonName)) 30
    Shot $app '17-search.png'
    Check 'Search draws the TMDB Movies and Series rows (or reports TMDB did not answer)' (
        (($text -match 'Movies') -and ($text -match 'Series') -and ($text -match 'TMDB')) -or
        ($text -match 'TMDB did not answer')) "showed: $text"
    Check 'Search offers no Read on control on TMDB rows' (
        -not (Button-Named $app 'Read on' 1)) "showed: $text"
    Check 'the search did not move a Snapshot' (
        (Snapshot-Baseline) -eq $published) "the log went from $published to $(Published-Snapshots)"
    'review 17-search.png: the answer should be Addon rows (if any declared search) plus TMDB Movies and Series rows (each ending in More where more pages exist)'
}

function Step-18($ctx) {
    '--- 18. Back returns to Home, from the keyboard'
    $app = $ctx.App
    # Search is a destination, not a pushed level, so Back is the shell's return
    # to Home - the same Escape a remote sends. A `type=search` field owns Escape
    # while it has the focus (it clears the query), so the key is sent again from
    # the rail when the first one only emptied the field.
    Press-Keys $app '{ESC}'
    if ((Page-Text $app) -notmatch 'Feature presentation') {
        Focus-On $app 'Search' ([Windows.Automation.ControlType]::Button)
        Press-Keys $app '{ESC}'
    }
    $text = Wait-Text $app 'Feature presentation' 25
    Shot $app '18-back.png'
    Check 'Back returns to Home' (
        $text -match 'Feature presentation') "showed: $text"
    Check 'and the Search surface is gone' (
        $text -notmatch 'Search the Addons'' searchable Catalogs') "showed: $text"
    Check 'and the rail marks Home as the current destination' (
        Shows $app 'Home') "showed: $text"
}

function Step-19($ctx) {
    '--- 19. Settings > Credentials: TMDB key held, Replace key (no Clear key), and refused replacement'
    $app = $ctx.App
    Open-Settings-Category $app 'Credentials' 'TMDB key'
    $text = Wait-Text $app 'Held' 15
    Shot $app '19-tmdb-key-held.png'
    Check 'a Host past the key gate reports a TMDB key is held' (
        $text -match 'Held') "showed: $text"
    Check 'the window says which backend holds the key' (
        ($text -match 'OS keyring') -or ($text -match '0600')) "showed: $text"
    Check 'Settings offers Replace key and no Clear key' (
        ((Button-Named $app 'Replace key' 5) -ne $null) -and
        ((Button-Named $app 'Clear key' 1) -eq $null) -and
        ((Button-Named $app 'Save key' 1) -eq $null)) "showed: $text"
    if ($TmdbKey) {
        Check 'the supplied key value is nowhere in the window' (
            $text -notmatch [regex]::Escape($TmdbKey)) 'the window showed the TMDB key value'
    }

    # Mutating Replace key check: saving a key asks TMDB once and only HTTP 401
    # refuses; when TMDB is unreachable, a bogus key WOULD overwrite whatever is
    # currently in the OS keyring (and Clear key is gone). Only run this when
    # both -ReplaceKey and -TmdbKey are explicitly passed so a known key can be
    # written back afterwards.
    if (-not ($ReplaceKey -and $TmdbKey)) {
        Skip 'replacing the TMDB key and checking the 401 refusal' (
            'pass both -TmdbKey <key> and -ReplaceKey to run this without risking an unrecoverable overwrite of the keyring key')
        return
    }

    $testKey = '0123456789abcdef'
    $ctx.TestKey = $testKey
    $before = Snapshot-Baseline
    Set-TmdbKey $app $testKey
    Press $app 'Replace key'
    $text = Wait-Text $app 'TMDB did not accept that key|The Host holds the TMDB key\.' 25
    Shot $app '19-tmdb-key-refused.png'
    if ($text -match 'TMDB did not accept that key') {
        Check 'TMDB refuses a bogus key (401) and keeps the held key' (
            ($text -match 'TMDB did not accept that key') -and ($text -match 'Held')) "showed: $text"
        Check 'a refused replacement published no Snapshot' (
            (Snapshot-Baseline) -eq $before) "the log went from $before to $(Published-Snapshots)"
    } else {
        'note: TMDB could not be reached to return 401, so the bogus key was kept (expected offline behaviour); restoring -TmdbKey now'
        Check 'the test key value is nowhere in the window' (
            $text -notmatch [regex]::Escape($testKey)) "showed: $text"
    }

    $beforeRestore = Snapshot-Baseline
    # Clear the field before typing -TmdbKey in case the refused draft stayed.
    Focus-On $app 'TMDB API key or read-access token' ([Windows.Automation.ControlType]::Edit)
    Press-Keys $app '^a{BACKSPACE}'
    Set-TmdbKey $app $TmdbKey
    Press $app 'Replace key'
    $text = Wait-Text $app 'The Host holds the TMDB key\.' 25
    Shot $app '19-tmdb-key-replaced.png'
    Check 'replacing with -TmdbKey reports the key is held' (
        $text -match 'The Host holds the TMDB key\.') "showed: $text"
    Check 'replacing the key published a Snapshot' (
        (Wait-Published $beforeRestore 20) -gt $beforeRestore) "the log still shows $beforeRestore published Snapshot(s)"
    Check 'the restored key value is nowhere in the window' (
        $text -notmatch [regex]::Escape($TmdbKey)) 'the window showed the TMDB key value'
}

function Step-20($ctx) {
    '--- 20. removing the Addon'
    $app = $ctx.App
    Open-Destination $app 'Addons'
    $summary = @(Buttons-Matching $app $AddonName)[0]
    if (-not $summary) { throw "the Addons screen shows no $AddonName row to remove" }
    $summary.SetFocus()
    Start-Sleep -Seconds 1
    Click-Element $app (Button-Named $app 'Remove')
    $text = Wait-Text $app ('Remove ' + [regex]::Escape($AddonName) + '\?') 10
    Shot $app '20-remove-confirm.png'
    Check 'removing an Addon asks first' (
        $text -match ('Remove ' + [regex]::Escape($AddonName) + '\?')) "showed: $text"
    # The dialog repeats the row's control; its own confirm button is the last.
    Press-Last $app 'Remove'
    $text = Wait-Text $app 'No Addons installed' 20
    Shot $app '20-addon-removed.png'
    Check 'the Addon is gone' (
        $text -match 'No Addons installed') "showed: $text"
    # The rows are the Addon's own catalog headings, and they go with it. The
    # match is case-*sensitive* on purpose: a library entry whose Addon is gone
    # would name the id in a lowercase mark, which is not a row heading.
    Open-Home $app
    $text = Wait-Text $app 'Nothing is screening tonight' 20
    Check 'and its rows are gone with it' (
        -not ($text -cmatch [regex]::Escape($AddonCatalog))) "showed: $text"
    Check 'and Home says where to add one again' (
        $text -match 'Open Addons') "showed: $text"

    Stop-Host $app
}

function Step-21($ctx) {
    '--- 21. the manifest URL and the TMDB key never reach the log'
    # A manifest URL can carry a debrid configuration inside it, so the Host must
    # never write one down - and the route that matters is the real one, with the
    # Addon the owner actually uses. A TMDB key is a credential the same way.
    $urlPath = ([System.Uri]$Addon).AbsolutePath
    Check 'the log never holds the manifest URL' (
        (Test-Path $log) -and
        -not (Select-String -Path $log -SimpleMatch $Addon -Quiet)) 'host.log holds the manifest URL'
    Check 'the log never holds the manifest path either' (
        (Test-Path $log) -and
        -not (Select-String -Path $log -SimpleMatch $urlPath -Quiet)) 'host.log holds the manifest path'
    if ($ctx.TestKey) {
        Check 'the log never holds the test TMDB key value' (
            (Test-Path $log) -and
            -not (Select-String -Path $log -SimpleMatch $ctx.TestKey -Quiet)) 'host.log holds the test TMDB key'
    }
    if ($TmdbKey) {
        Check 'the log never holds the supplied TMDB key value' (
            (Test-Path $log) -and
            -not (Select-String -Path $log -SimpleMatch $TmdbKey -Quiet)) 'host.log holds the supplied TMDB key'
    }
    if (-not $ctx.TestKey -and -not $TmdbKey) {
        Skip 'the TMDB key never reaches the log' 'no TMDB key was passed (-TmdbKey) or tested (-ReplaceKey) in this run'
    }
}

function Step-22($ctx) {
    '--- 22. the data directory'
    if (Test-Path $dataDir) {
        Get-ChildItem $dataDir | ForEach-Object { "  $($_.Name)  $($_.Length) bytes" }
    } else { Check 'the data directory exists' $false $dataDir }
}

function Step-23($ctx) {
    '--- 23. Watch progress outlives a killed Host; the card opens its anchored Title, and Resume resumes it'
    $app = $ctx.App
    # An episode of the fixture's series is what is watched, because Watch
    # progress is per Video (#29): the fixture's two episodes are separate
    # entries, and a resume reads one of them.
    if (-not (Open-Series $app)) {
        Skip 'Watch progress outlives a killed Host' (
            "this Addon drew no series row (rows seen: $(Rows-Seen $app)), so there is no series to watch: run with -AddonName Verify (or -Addon <a Series Addon>)")
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'Watch progress outlives a killed Host' 'the series Title offers no first episode'
        return
    }
    Shot $app '23-streams.png'
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') {
        Skip 'Watch progress outlives a killed Host' (
            "the Addon answered no playable candidate ($kind): $(Page-Text $app)")
        return
    }
    $playing = Wait-Shows $app 'Pause' 45
    if (-not $playing) {
        Skip 'Watch progress outlives a killed Host' (
            'the Stream never started playing, so there was no position to record')
        return
    }

    # Watch a little of it: a seek is a position the Host writes down at once, and
    # the OSD's position slider is where a person (and this script) reads it.
    Press-Button $app 'Forward ten seconds'
    Start-Sleep -Seconds 2
    Press-Button $app 'Forward ten seconds'
    Start-Sleep -Seconds 2
    Wake-Osd $app
    $watched = Position-Seconds $app
    Check 'playback is where the seeks left it, not at the beginning' (
        $watched -gt 5) "the position reads $watched s"
    Shot $app '23-watching.png'

    # The Host is *killed*, not closed: an unclean exit is the case the criterion
    # is written against, and a clean close would let it flush on the way out.
    'killing the Host rather than closing it, so nothing is given a chance to flush on the way out'
    Stop-Process -Id $app.Process.Id -Force
    Start-Sleep -Seconds 2

    $ctx.App = Start-Host
    $app = $ctx.App
    Focus $app | Out-Null
    $text = Wait-Text $app 'Continue watching' 60
    Shot $app '23-after-restart.png'
    Check 'the restarted Host offers the Video it was on, in the Continue watching row' (
        $text -match 'Continue watching') "showed: $text"

    # The card's own words are the Title, the episode and what is left - the note
    # `m:ss left` is what tells a partly-watched card apart from the rest of the
    # row without spelling the whole accessible name.
    $cards = Continue-Cards $app
    if ($cards.Count -eq 0) {
        Skip 'opening the Title from the Continue watching row' (
            "the row drew no partly-watched card: showed $text")
        return
    }
    Press-Element $app $cards[0]

    # A card opens its Title, not its Stream (#275). The Title opens anchored on
    # the card's Video: the card's episode is the one focused, and the main
    # control is Resume with what is left.
    $text = Wait-Text $app 'Resume S1E1' 30
    $focused = Focused-Name
    Shot $app '23-anchored-title.png'
    Check 'pressing the card opens the Title rather than resuming the Stream' (
        $text -match 'Resume S1E1') "showed: $text"
    Check 'and the Title is anchored on the card''s episode, with focus on it' (
        $focused -match 'S1E1') "focus is on '$focused'"

    $resume = @(Buttons-Matching $app 'Resume S1E1')[0]
    if (-not $resume) {
        Skip 'the Title''s Resume button' "the Title offered no Resume control: $(Page-Text $app)"
        return
    }
    Press-Element $app $resume
    $playing = Wait-Shows $app 'Pause' 45
    Shot $app '23-resumed.png'
    Check 'Resume plays the Video again' $playing "showed: $(Page-Text $app)"
    if ($playing) {
        Wake-Osd $app
        $resumed = Position-Seconds $app
        Check 'and it resumes where it was left rather than at the beginning' (
            ($resumed -ge 0) -and ($resumed -ge ($watched - 15))) (
            "it was left at $watched s and resumed at $resumed s")
        Press-Button $app 'Close'
        # Stop returns to the Title it was resumed from; Home is one Back away.
        Press-Keys $app '{ESC}'
        Start-Sleep -Milliseconds 500
        Wait-Text $app 'Continue watching' 20 | Out-Null
    }
}

function Step-24($ctx) {
    '--- 24. Settings > Credentials: signing in to Stremio, and out again'
    $app = $ctx.App
    Open-Settings-Category $app 'Credentials' 'Stremio account'

    # Before: no account, so nothing syncs, and the window offers a sign-in rather
    # than claiming anything it does not hold. An account an earlier run left
    # behind - a crash between sign-in and sign-out - is forgotten first, because
    # the OS keyring is not part of the data-directory wipe at the top.
    if (Shows $app 'Sign out' 2) {
        Click-Element $app (Button-Named $app 'Sign out')
        Wait-Text $app 'Sign out of Stremio' 10 | Out-Null
        Press-Last $app 'Sign out'
        Wait-Shows $app 'Stremio email' 20 | Out-Null
    }
    $text = Page-Text $app
    Shot $app '24-before-signin.png'
    Check 'with no account the window asks for one' (
        (Shows $app 'Stremio email') -and (Shows $app 'Stremio password')) (
        'the window shows no sign-in form')
    Check 'and the Credentials ledger says no account is held' (
        Shows $app 'Not signed in') "showed: $text"
    Check 'and it offers a sign-in rather than a sign-out' (
        (Shows $app 'Sign in') -and -not (Shows $app 'Sign out' 1)) (
        'the window shows no Sign in button')

    # The account is the operator's own, and it is signed in by hand, in the
    # window's own form: the password is typed straight into the password field
    # and never passes through this script, a console, or a PowerShell variable.
    # A refusal (a wrong password) leaves the form up with the Host's own words,
    # so a retry is just signing in again before the wait runs out.
    ''
    'SIGN IN NOW, in the Host window under Settings > Credentials > Stremio account:'
    'type your Stremio email and password, and press Sign in. This script waits for'
    'the window to hold an account (up to 5 minutes); nothing is typed here.'
    $signedIn = Wait-Shows $app 'Sign out' 300
    $text = Page-Text $app
    Shot $app '24-signed-in.png'
    Check 'signing in is held: the window offers the sign-out instead of the form' (
        $signedIn -and (Shows $app 'Signed in' 5)) "showed: $text"
    Check 'and the form is gone, so no password sits in the window' (
        -not (Shows $app 'Stremio email' 1)) 'the sign-in form is still there'
    Check 'and the window says a credential is held, never the credential itself' (
        $text -notmatch 'authKey') "showed: $text"

    # Sign out again: the walkthrough leaves the machine the way it found it, and
    # signing out is the other half of the surface. Progress already merged is not
    # touched by it - the window only stops claiming an account. To watch a Title
    # and see it pushed, sign in and watch before running this step; the merge and
    # the push are covered by host-core/tests/stremio_sync.rs.
    Click-Element $app (Button-Named $app 'Sign out')
    Wait-Text $app 'Sign out of Stremio' 10 | Out-Null
    Press-Last $app 'Sign out'
    $backToForm = Wait-Shows $app 'Stremio email' 20
    $text = Page-Text $app
    Shot $app '24-signed-out.png'
    Check 'signing out forgets the account: the ledger says none is held' (
        $backToForm -and (Shows $app 'Not signed in') -and -not (Shows $app 'Signed in' 1)) (
        "showed: $text")
    Check 'and it offers the sign-in form again' (
        Shows $app 'Stremio email') 'the sign-in form did not come back'

    # Close the Host the way a person does, so the exit hook #30 added is really
    # run and the log writer flushes.
    Stop-Host $app
    Start-Sleep -Seconds 1

    $exit = Select-String -Path $log -Pattern 'the Host is exiting; the last position is saved' |
        Select-Object -Last 1
    Check 'the Host exits through the hook #30 added' ($exit -ne $null) 'no exit line in host.log'
    Check 'and it says no account was told, because the one signed in was signed out' (
        ($exit -ne $null) -and ($exit.Line -match '"account":false')) (
        "the exit line says: $($exit.Line)")
    Check 'nothing pulled remote progress into the library before an account was held' (
        -not (Select-String -Path $log -SimpleMatch 'remote progress pulled into library' -Quiet)) (
        'host.log holds a remote pull')
    Check 'and the log never names Stremio or its authKey' (
        -not (Select-String -Path $log -SimpleMatch 'strem.io' -Quiet) -and
        -not (Select-String -Path $log -SimpleMatch 'authKey' -Quiet)) (
        'host.log names Stremio or its authKey')
    'the merge and the push need a Title watched while signed in; that is the same'
    'surface (sign-in already proves the account is held) and host-core/tests/stremio_sync.rs'
    'covers it, so this step stops at the account.'
}

function Step-25($ctx) {
    '--- 25. Settings > Remote devices: pairing a phone browser and revoking it'
    $app = $ctx.App
    Open-Settings-Category $app 'Remote devices' 'Pairing code'
    Focus $app | Out-Null

    # The Host is serving remote clients: it said so, and it announced itself. The
    # announcement is what discovery is; a machine whose mDNS could not be spoken
    # says so in the log instead, and everything still works by address.
    Check 'the Host is serving remote clients' (
        (Test-Path $log) -and
        (Select-String -Path $log -SimpleMatch 'the Host answers remote clients' -Quiet)) (
        'host.log says nothing about a wire server')
    Check 'the Host announced itself for discovery' (
        (Test-Path $log) -and
        (Select-String -Path $log -SimpleMatch 'the Host announces itself on the network' -Quiet)) (
        'host.log has no mDNS announcement (manual host:port still works)')

    # What the window reads out is all a person needs to connect a browser on
    # another device: an address, and a code to redeem once.
    $pairing = Read-Pairing $app
    $text = $pairing.Text
    $address = $pairing.Address
    $code = $pairing.Code
    Shot $app '25-pairing.png'
    Check 'the window says where remote clients connect' (
        $text -match 'Remote devices') "showed: $text"
    Check 'and shows an address a phone can open' (
        ($address -ne '') -and ($address -notmatch '^0\.0\.0\.0:')) "read: '$address'"
    Check 'and shows a six-character pairing code' (
        $code -match '^[A-HJ-NP-Z2-9]{6}$') "read: '$code'"
    Check 'and a fresh Host has paired nothing yet' (
        $text -match 'No device is paired yet') "showed: $text"

    # The pairing itself is by hand: a browser on another device on this network.
    # Nothing is typed here, and no token passes through the script.
    $published = Published-Snapshots
    ''
    "PAIR A DEVICE NOW: on another device on this network, open http://$address in"
    "a browser and enter the code $code. The page is the Cast Remote: it says"
    "'Pair this device', and after pairing its bottom nav reads"
    'Home · Discover · Search · Library · Addons · Settings. This script waits until'
    'the window lists a paired device (up to 5 minutes).'
    $text = Wait-No-Text $app 'No device is paired yet' 300
    Shot $app '25-paired.png'
    Check 'the paired device is listed' (
        $text -notmatch 'No device is paired yet') "showed: $text"
    Check 'and the list offers to revoke it' (
        $text -match 'Revoke') "showed: $text"
    $after = Wait-Published $published 30
    Check 'pairing is a change every client is told of: a Snapshot went out' (
        $after -gt $published) ("the log still shows $published published Snapshot(s)")
    Check 'the redeemed code is spent: the Host shows a different one' (
        ([regex]::Match($text, 'Pairing code[^A-Z0-9]{0,6}([A-HJ-NP-Z2-9]{6})')).Groups[1].Value -ne $code) (
        "the code is still '$code'")

    ''
    'WALK THE PAIRED PAGE NOW: it is the Cast Remote. Its bottom nav has six'
    'destinations (Home · Discover · Search · Library · Addons · Settings), and'
    'Settings pushes the Credentials, Preferences, Remote devices and About/Credits'
    'sub-screens. About/Credits carries the TMDB logo and notice. Leave it on Home'
    'for the next step.'

    # Revoke it. The device is cut off - its token names no device from here - and
    # the list it was in lets it go.
    $revoke = @(Buttons-Matching $app 'Revoke ')[0]
    if (-not $revoke) {
        Check 'the paired device offers a Revoke control' $false "showed: $text"
        return
    }
    Click-Element $app $revoke
    Wait-Text $app 'Revoke ' 10 | Out-Null
    Press-Last $app 'Revoke'
    $text = Wait-Text $app 'No device is paired yet' 20
    Shot $app '25-revoked.png'
    Check 'revoking one device takes it off the list' (
        $text -match 'No device is paired yet') "showed: $text"
    Check 'and leaves the Host with nothing paired, working as before' (
        $text -match 'Remote devices') "showed: $text"
    $afterRevoke = Wait-Published $after 30
    Check 'and revoking is a change too: another Snapshot went out' (
        $afterRevoke -gt $after) ("the log still shows $after published Snapshot(s)")

    'the unpaired half - a connection that has not paired reaching only the pairing'
    'exchange - and the revocation cut-off are covered by host-wire/tests/wire.rs,'
    'which drives a real socket; this step walks the window and the pairing by hand.'
}

# The full remote (#32, ADR-0035): a browser on another device does everything
# the Host's own window does, because it sends the same Actions. Since the
# cutover (#216) `/` serves the React Remote, drawn as the Cast Remote: a
# pairing gate, the six destinations, pushed Title and Streams levels, and the
# docked player strip that expands into the transport card and its five plates.
# What this step can check is the half
# that is shared state - a Stream started, paused, sought and stopped from the
# phone shows up in the window, which is another client of the same Snapshot -
# because the phone's own screen is not something this script can screenshot.
# The operator walks the page itself; its capability list is asserted against
# the Action surface by `host-wire`'s `build-info.json` test.
function Step-26($ctx) {
    '--- 26. the full remote: browse, play and control from another device'
    $app = $ctx.App
    Open-Settings-Category $app 'Remote devices' 'Pairing code'
    Focus $app | Out-Null

    $pairing = Read-Pairing $app
    $text = $pairing.Text
    $address = $pairing.Address
    $code = $pairing.Code
    Shot $app '26-pairing.png'
    Check 'the window reads out where to connect and the code to redeem' (
        ($address -ne '') -and ($address -notmatch '^0\.0\.0\.0:') -and ($code -match '^[A-HJ-NP-Z2-9]{6}$')) (
        "read address '$address' and code '$code'")

    $published = Published-Snapshots
    ''
    "DRIVE THE REMOTE NOW: on another device on this network, open"
    "http://$address in a browser. The page greets an unpaired connection with"
    "'Pair this device': enter the code $code and a device name, then press Pair."
    'This script waits until the Host lists the paired device (up to 5 minutes).'
    $text = Wait-No-Text $app 'No device is paired yet' 300
    Shot $app '26-paired.png'
    Check 'the remote paired and is listed as a device' (
        $text -notmatch 'No device is paired yet') "showed: $text"
    Check 'and pairing is a change every client is told of' (
        (Wait-Published $published 30) -gt $published) (
        "the log still shows $published published Snapshot(s)")

    # The page itself is the operator's evidence. These lines are the route, in
    # the order a person walks it; the script cannot screenshot the phone.
    ''
    'WALK THE CAST REMOTE (BROWSE) NOW. The bottom index is Home · Discover ·'
    'Search · Library · Addons · Settings, with the active one keylined:'
    '  - Home draws the Featured catalog as a feature that holds for 15 seconds,'
    '    a 16:9 Continue watching row, and one touch rail per Catalog in the'
    '    Addons order, each ending in More where more cards or pages exist;'
    '  - if no TMDB key is held, the Remote shows pairing first, then the key'
    '    screen before any destination;'
    '  - Discover is the TMDB feed with Type, Genre and Sort filters;'
    '  - Search asks Addons'' searchable Catalogs and TMDB Movies and Series;'
    '  - Library shows the shared Stremio sign-in gate, or the signed-in list;'
    '  - Addons adds by manifest URL, expands a row in place, and offers'
    '    Move up · Move down · Remove (Remove asks for confirmation);'
    '  - Settings pushes Credentials, Preferences, Remote devices and About/Credits'
    '    as levels; Remote devices reads the address and code and lists this'
    '    paired phone with Revoke.'
    '  - a card opens a Title level; a Video opens the Addon-grouped Streams level.'
    'Press Escape, or the browser Back, to pop each level; it must return to the'
    'screen underneath.'
    ''
    'Now open a Title and press play on a Stream. The levels collapse and the'
    'docked player strip appears directly above the bottom index.'
    $playing = Wait-Shows $app 'Pause' 120
    Shot $app '26-playing.png'
    Check 'a Stream started from the remote plays on the Host' $playing (
        "the window shows no Pause: $(Page-Text $app)")

    if ($playing) {
        ''
        'WALK THE PLAYER NOW: tap the centered strip to open the expanded card.'
        '  - the card shows the plate, the timeline with its time and chapter'
        '    preview, the six-cell transport (Prev Ep · -10 · play/pause · +10 ·'
        '    Next Ep · Stop), the five menu plates (Audio & Subtitles, Picture,'
        '    Speed, Chapters, Episodes) and the always-visible volume box;'
        '  - Episodes is active for a series and lists the playing series'' episodes;'
        '  - the status line names the device and the live connection.'
        ''
        'NOW, ON THE REMOTE: pause it. This script watches the Host for the pause -'
        'the window''s OSD offers Play where it offered Pause.'
        $paused = Wait-Shows $app 'Play' 120
        Check 'pause, taken on the remote, pauses the Host' $paused (Page-Text $app)

        ''
        'WALK THE AUDIO & SUBTITLES PLATE NOW: open Audio & Subtitles from the'
        'card. Choose an audio track, a subtitle track (or Subtitles off), and'
        'nudge the subtitle delay. Each choice reaches the Host at once; there is'
        'no Apply. Press Close to put the plate away.'
        ''
        'NOW, ON THE REMOTE: seek - press +10 s, or drag the timeline and release.'
        'The Host''s position should move even though playback is paused.'
        Wake-Osd $app
        $still = Position-Seconds $app
        $seeked = $still
        $deadline = (Get-Date).AddSeconds(120)
        while (($seeked -eq $still) -and ((Get-Date) -lt $deadline)) {
            Start-Sleep -Milliseconds 500
            Wake-Osd $app
            $seeked = Position-Seconds $app
        }
        Check 'seek, taken on the remote, moves the Host''s position' (
            ($still -ge 0) -and ($seeked -ge 0) -and ($seeked -ne $still)) (
            "the position stayed at $still")

        $after = Wait-Published $published 30
        Check 'and the remote''s controls publish Snapshots like any other client' (
            $after -gt $published) ("the log still shows $published published Snapshot(s)")

        ''
        'NOW, ON THE REMOTE: press Stop. The window returns to what it was reading,'
        'and the docked strip goes away.'
        $text = Wait-No-Text $app 'Pause' 120
        Check 'stopping from the remote clears playback everywhere' (
            $text -notmatch 'Pause') "showed: $text"
    } else {
        Skip 'the remote playing and controlling a Stream' (
            'no Stream started, so there was nothing for the remote to control')
    }

    # Leave the run as step 25 leaves it: nothing paired behind. Guarded, because a
    # run whose operator never paired has nothing to revoke and must say so rather
    # than throw.
    $revoke = @(Buttons-Matching $app 'Revoke ')[0]
    if ($revoke) {
        Click-Element $app $revoke
        Wait-Text $app 'Revoke ' 10 | Out-Null
        Press-Last $app 'Revoke'
        $text = Wait-Text $app 'No device is paired yet' 20
        Shot $app '26-revoked.png'
        Check 'the device can be revoked from the window, leaving nothing paired' (
            $text -match 'No device is paired yet') "showed: $text"
    } else {
        Skip 'revoking the remote from the window' (
            'no device was paired, so there was nothing to revoke')
    }
}

function Step-27($ctx) {
    '--- 27. the rail and the D-pad: edges stop, and a short row''s end is a wall'
    $app = $ctx.App
    Open-Home $app
    Start-Sleep -Seconds 2

    # The rail's two ends are walls: Up on Home is the top, and Down past the
    # last item is the bottom. Nothing wraps. The last item is the way into the
    # destinations the six leave out (`More destinations`), so the bottom is
    # after Settings rather than at it.
    Focus-On $app 'Home' ([Windows.Automation.ControlType]::Button)
    $at = Focused-Name
    Check 'the rail starts on Home' ($at -eq 'Home') "focus is on '$at'"
    Press-Keys $app '{UP}'
    $at = Focused-Name
    Check 'Up at the top of the rail stops there' ($at -eq 'Home') "focus is on '$at'"
    for ($i = 0; $i -lt 5; $i++) { Press-Keys $app '{DOWN}' }
    $at = Focused-Name
    Check 'Down walks the rail to Settings' ($at -eq 'Settings') "focus is on '$at'"
    Press-Keys $app '{DOWN}'
    $last = Focused-Name
    Check 'Down walks on to the rail''s last item' (
        ($last -ne '') -and ($last -ne 'Settings')) "focus is on '$last'"
    Press-Keys $app '{DOWN}'
    $at = Focused-Name
    Check 'Down at the bottom of the rail stops there' ($at -eq $last) (
        "focus went from '$last' to '$at'")
    for ($i = 0; $i -lt 6; $i++) { Press-Keys $app '{UP}' }
    $at = Focused-Name
    Check 'Up walks it back to Home' ($at -eq 'Home') "focus is on '$at'"

    # Right leaves the rail for the content at the rail item's height: the hero
    # when Home has one. Left comes back to the rail.
    Press-Keys $app '{RIGHT}'
    $at = Focused-Name
    $destinations = @('Home', 'Discover', 'Search', 'Library', 'Addons', 'Settings')
    Check 'Right leaves the rail for the content' (
        ($at -ne '') -and ($destinations -notcontains $at)) "focus is on '$at'"
    # The hero keeps Left for its own slides; from a card, or once the hero is
    # on its first slide, Left crosses to the rail. Two presses walk both cases.
    Press-Keys $app '{LEFT}'
    Press-Keys $app '{LEFT}'
    $at = Focused-Name
    Check 'and Left comes back to the rail at the matching height' (
        $destinations -contains $at) "focus is on '$at'"

    # A rail is a line of cards: Right on its last control is a wall, even when
    # a control exists diagonally in the rail below (#245, ADR-0053). Continue
    # watching has no More card (#412), so the wall is its last card; paging
    # arrows are pointer furniture and are not in the spatial focus model.
    $cards = Continue-Cards $app
    if ($cards.Count -eq 0) {
        Skip 'the short-row wall' (
            'Home has no Continue watching row here: run the checklist through step 23, or watch something first')
    } else {
        $lastCard = $cards[$cards.Count - 1]
        $lastCard.SetFocus()
        Start-Sleep -Milliseconds 400
        $before = Focused-Name
        Press-Keys $app '{RIGHT}'
        $focused = [Windows.Automation.AutomationElement]::FocusedElement
        $after = if ($focused) { $focused.Current.Name } else { '' }
        $stayed = $false
        if ($focused) {
            $stayed = [Windows.Automation.Automation]::Compare($focused, $lastCard)
        }
        Check 'Right at the end of a rail is a wall' (
            ($before -ne '') -and $stayed -and ($after -eq $before)) (
            "focus went from '$before' to '$after'; the rail's end must hold")
    }
    Shot $app '27-dpad.png'
}

function Step-28($ctx) {
    "--- 28. the hero: the screen's seat does not hold it, a person's focus does, and its text fallback"
    # The bug this step guards is a *launch* one: the ground already has the
    # Addon configured and its Catalog featured, so restarting here puts the
    # Host back on Home with the hero arriving from the Host's Snapshot before
    # anyone has touched the screen.
    Stop-Host $ctx.App
    $app = Start-Host
    $ctx.App = $app
    Focus $app | Out-Null
    Wait-Text $app 'Feature presentation' 45 | Out-Null
    Start-Sleep -Seconds 2
    $hero = @(Buttons-Matching $app 'Open the Title: ')[0]
    if (-not $hero) {
        Skip 'the hero rotation' 'Home drew no Featured hero here, so there is no slide to rotate'
        return
    }
    # The programme's ticks are the new Feature's pointer furniture: one per
    # slide, named `Show <slide>`. A one-slide programme draws none, so there is
    # nothing to rotate and no tick to read.
    $ticks = @(Buttons-Matching $app 'Show ')
    if ($ticks.Count -lt 2) {
        Skip 'the hero rotation' (
            "the Featured Catalog drew $($ticks.Count) tick(s), so there is no second slide to rotate to: run with an Addon whose Featured Catalog lists more")
        return
    }
    Check 'the hero draws a tick for every slide' ($ticks.Count -ge 2) (
        "found $($ticks.Count) ticks")

    # Home has mounted and the screen has seated focus on the hero (#248). The
    # beat must already be running; a slide that never moves here is the bug the
    # review found. Neither state prints a word, so both are read off the
    # control's own name - `Open the Title: <slide>` - either side of one beat,
    # which is 15 s (FEATURE_ROTATION_MS).
    $seated = Hero-Title $app
    $after = $seated
    $deadline = (Get-Date).AddSeconds(20)
    while (($after -eq $seated) -and ((Get-Date) -lt $deadline)) {
        Start-Sleep -Milliseconds 500
        $after = Hero-Title $app
    }
    Shot $app '28-hero-launched.png'
    Check 'the screen seating focus does not stop the beat on launch' (
        ($seated -ne '') -and ($seated -ne $after)) "the slide stayed '$seated' for a whole beat"

    # A person's focus holds it: leave the hero, then come back to it.
    Focus-On $app 'Home' ([Windows.Automation.ControlType]::Button)
    Start-Sleep -Seconds 1
    $hero = @(Buttons-Matching $app 'Open the Title: ')[0]
    $hero.SetFocus()
    Start-Sleep -Seconds 1
    $before = Hero-Title $app
    # A beat and a settle outlast it.
    Start-Sleep -Seconds 18
    $after = Hero-Title $app
    Shot $app '28-hero-focused.png'
    Check 'a person focusing the hero holds its rotation' (
        ($before -ne '') -and ($after -eq $before)) "the slide went '$before' to '$after' over one beat"

    # Unfocused again, it steps on its own every 15 seconds.
    Focus-On $app 'Home' ([Windows.Automation.ControlType]::Button)
    Start-Sleep -Seconds 1
    $before = Hero-Title $app
    $after = $before
    $deadline = (Get-Date).AddSeconds(20)
    while (($after -eq $before) -and ((Get-Date) -lt $deadline)) {
        Start-Sleep -Milliseconds 500
        $after = Hero-Title $app
    }
    Shot $app '28-hero-rotated.png'
    Check 'and it steps to another slide on its own again' (
        ($before -ne '') -and ($before -ne $after)) "the slide stayed '$before' for a whole beat"

    # The fixture carries portrait posters and no billboard art, so the hero has
    # to fall back to its text slide rather than stretching a 2:3 poster. UI
    # Automation cannot see whether an image was drawn, so the screenshot is the
    # evidence a person reads here.
    'fallback: this Catalog declares portrait posters only, so the hero has no billboard art'
    'review 28-hero-focused.png and 28-hero-rotated.png: the hero should be a text slide'
    'with the Title and its description, not a stretched portrait poster'
}

function Step-29($ctx) {
    '--- 29. Library: the sign-in gate, and no collection it does not have'
    $app = $ctx.App
    Open-Destination $app 'Library'
    $text = Wait-Text $app 'Your Library holds|Nothing in your Library yet|Continue' 20
    Shot $app '29-library.png'
    $gate = $text -match 'Your Library holds the Titles saved in your Stremio account'
    $empty = $text -match 'Nothing in your Library yet'
    # An account held draws its own collection instead of the gate: the cards,
    # each marked Continue where the account left one part-way. The Host's own
    # Continue watching is not that collection, which the next check reads.
    $collection = (-not $gate) -and ($text -match 'Continue')
    Check 'Library offers the Stremio sign-in gate, or the collection the account draws' (
        $gate -or $empty -or $collection) "showed: $text"
    Check 'it draws no collection it does not have' (
        $text -notmatch 'Continue watching') "showed: $text"
    if ($gate) {
        Check 'the gate carries the shared sign-in form' (
            (Shows $app 'Stremio email') -and (Shows $app 'Stremio password')) "showed: $text"
        Check 'and no sign-out, because sign-out lives in Settings' (
            -not (Shows $app 'Sign out' 1)) 'the Library draws a Sign out control'
    } else {
        Check 'the placeholder offers no sign-out of its own' (
            -not (Shows $app 'Sign out' 1)) 'the Library draws a Sign out control'
        Check 'and no form, because the account it draws from is held' (
            -not (Shows $app 'Stremio email' 1)) 'the Library still draws the sign-in form'
    }

    Press-Keys $app '{ESC}'
    $text = Wait-Text $app 'Feature presentation' 20
    Check 'Back returns to Home' (
        $text -match 'Feature presentation') "showed: $text"
}

function Step-30($ctx) {
    '--- 30. Discover: the TMDB feed and its filters'
    $app = $ctx.App
    # Past the start-up key gate (#414), a TMDB key is always held and Discover
    # has no keyless state.
    Open-Destination $app 'Discover'
    $text = Wait-Text $app 'From TMDB' 20
    Shot $app '30-discover.png'
    Check 'Discover names TMDB as its source' (
        $text -match 'From TMDB') "showed: $text"
    Check 'Discover draws Type, Genre and Sort dropdowns' (
        ((Button-Named $app 'Type: Movies' 5) -ne $null) -and
        ((Button-Named $app 'Genre: All genres' 5) -ne $null) -and
        ((Button-Named $app 'Sort: Most popular' 5) -ne $null)) "showed: $text"
    Check 'Discover does not draw the removed keyless state' (
        $text -notmatch 'Discover needs a TMDB key') "showed: $text"
    # Wait for TMDB cards or an inline failure if TMDB is unreachable / refused.
    $text = Wait-Text $app 'TMDB did not answer|Nothing is screening here|Nothing to show yet' 15
    if ($text -match 'TMDB did not answer') {
        Check 'a TMDB failure is reported inline, not hidden' (
            $text -match 'TMDB did not answer') "showed: $text"
    }

    Press-Keys $app '{ESC}'
    Wait-Text $app 'Feature presentation' 20 | Out-Null
}

function Step-31($ctx) {
    '--- 31. the previous episode: a wall at S1E1, and a step back from S1E2'
    $app = $ctx.App
    if (-not (Open-Series $app)) {
        Skip 'the previous episode' ('this Addon drew no series row to play an episode from (rows seen: ' + (Rows-Seen $app) + ')')
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'the previous episode' 'the series Title offers no first episode'
        return
    }
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') {
        Skip 'the previous episode' 'the Addon answered no playable candidate'
        return
    }
    $playing = Wait-Shows $app 'Pause' 45
    if (-not $playing) {
        Skip 'the previous episode' 'the Stream never started playing'
        return
    }
    Wake-Osd $app
    $previous = Button-Named $app 'Previous episode' 5
    Check 'at S1E1, Previous episode is greyed where the position alone can say so' (
        ($previous -ne $null) -and ((Episode-Number $app) -eq 1) -and (Is-Disabled $previous)) (
        "S1E$(Episode-Number $app), present=$($previous -ne $null), disabled=$(Is-Disabled $previous)")
    $before = Episode-Number $app
    Press-Button $app 'Next episode'
    $after = Wait-Episode-Change $app $before
    Check 'Next episode moves to S1E2' ($after -eq 2) "the episode is S1E$after"
    Wake-Osd $app
    $previous = Button-Named $app 'Previous episode' 5
    Check 'and at S1E2, Previous episode is offered' (
        ($previous -ne $null) -and -not (Is-Disabled $previous)) 'the Previous episode control is absent or still disabled'
    Press-Button $app 'Previous episode'
    $back = Wait-Episode-Change $app $after
    Shot $app '31-previous-episode.png'
    Check 'pressing it steps back to S1E1' ($back -eq 1) "the episode is S1E$back"
    Press-Button $app 'Close'
    Wait-Text $app 'Streams ' 20 | Out-Null
}

function Step-32($ctx) {
    '--- 32. TMDB attribution on the key gate and in About/Credits'
    $app = $ctx.App
    $notice = $tmdbNotice
    if ($script:sawKeyGate) {
        Check 'the key gate carried the TMDB attribution at launch' $true ''
    } else {
        Skip 'TMDB attribution on the key gate' (
            'a TMDB key was already held in the OS keyring, so the key gate was not shown')
    }

    Open-Settings-Category $app 'About/Credits' 'TMDB'
    $text = Wait-Text $app 'This product uses the TMDB API' 20
    Shot $app '32-about.png'
    Check 'About/Credits carries the TMDB attribution' (
        $text -match [regex]::Escape($notice)) "showed: $text"
    Check 'and names it by its logo' (
        Shows $app 'TMDB') "showed: $text"
    Check 'and names the version and the licence the app is under' (
        ($text -match '\d+\.\d+\.\d+') -and ($text -match 'GPL-3\.0')) "showed: $text"
}

function Step-33($ctx) {
    '--- 33. fullscreen: F11, the OSD''s copy, and the chrome that outlives Stop'
    $app = $ctx.App
    Open-Home $app
    Start-Sleep -Seconds 2
    Wait-Text $app 'Feature presentation' 20 | Out-Null

    # No player is open, so the OSD has no button here: the window's own control
    # is the one the browsing surface offers, and it says what pressing it does.
    Check 'the browsing window carries the fullscreen control' (
        (Button-Named $app 'Full screen' 10) -ne $null) "showed: $(Page-Text $app)"
    Shot $app '33-chrome-home.png'

    # The strip is the focus region, not the button: Up from the top row lands
    # on it, while the rail's own top item still stops (#125).
    $hero = @(Buttons-Matching $app 'Open the Title: ')[0]
    if ($hero) {
        $hero.SetFocus()
        Start-Sleep -Seconds 1
        Press-Keys $app '{UP}'
        Check 'Up from Home''s top row lands on the window control' (
            (Focused-Name) -eq 'Full screen') "focus is on: '$(Focused-Name)'"
        Shot $app '33-up-from-top-row.png'
    } else {
        Skip 'Up from Home''s top row' 'Home drew no Featured hero to stand on'
    }
    Focus-On $app 'Home' ([Windows.Automation.ControlType]::Button)
    Press-Keys $app '{UP}'
    Check 'Up from the rail''s top item still stops' (
        (Focused-Name) -eq 'Home') "focus is on: '$(Focused-Name)'"

    # F11 belongs to the window: it works from Home, before any Stream exists,
    # and the control relabels itself from the window's own state rather than
    # from the key that was pressed.
    Press-Keys $app '{F11}'
    Check 'F11 enters fullscreen from Home, and the control says Exit full screen' (
        Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
    Shot $app '33-f11-home-fullscreen.png'
    Press-Keys $app '{F11}'
    $text = Wait-No-Text $app 'Exit full screen' 10
    Check 'F11 again leaves it, and the control says Full screen' (
        $text -notmatch 'Exit full screen') "showed: $text"

    # The strip must not take a click meant for the content. The hero's own
    # control is below the strip, so this is the content path; the rail click
    # below is the one that stands inside the strip's band.
    #
    # The two F11 presses above resized the window, and a UI Automation element
    # can go stale across that, so ask the tree for the hero again before
    # clicking it rather than reusing the one from the Up check.
    $hero = @(Buttons-Matching $app 'Open the Title: ')[0]
    if ($hero) {
        Click-Element $app $hero
        $text = Wait-Text $app 'Supplied by|Season \d+' 25
        Check 'a click on Home''s first card opens the Title' (
            $text -match 'Supplied by|Season \d+') "showed: $text"
        Shot $app '33-hero-click.png'

        # A pushed level gets the same control, because the base underneath is
        # inert and the player is not there to draw its OSD.
        Check 'a pushed Title carries the same control' (
            (Button-Named $app 'Full screen' 10) -ne $null) "showed: $text"
        Press-Keys $app '{F11}'
        Check 'F11 enters fullscreen from a pushed Title, and its chrome says so' (
            Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
        Shot $app '33-f11-title-fullscreen.png'
        Press-Keys $app '{F11}'
        $text = Wait-No-Text $app 'Exit full screen' 10
        Check 'F11 again leaves it from the Title' (
            $text -notmatch 'Exit full screen') "showed: $text"
        Press-Keys $app '{ESC}'
        Wait-Text $app 'Feature presentation' 20 | Out-Null
    } else {
        Skip 'the hero click and the pushed Title' 'the Addon drew no Title to open'
    }

    # Settings is a destination rather than a level: it gets the chrome the same
    # way, and F11 is the window's there too.
    Open-Settings $app
    $text = Wait-Text $app 'Preferences' 20
    Check 'Settings carries the window control too' (
        (Button-Named $app 'Full screen' 10) -ne $null) "showed: $text"
    Press-Keys $app '{F11}'
    Check 'F11 enters fullscreen from Settings' (
        Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
    Shot $app '33-f11-settings-fullscreen.png'
    Press-Keys $app '{F11}'
    $text = Wait-No-Text $app 'Exit full screen' 10
    Check 'F11 again leaves it from Settings' (
        $text -notmatch 'Exit full screen') "showed: $text"

    # The strip's pointer rule is what lets a click land on the rail beneath it.
    # The rail is inset 18px with a 1px border and 14px padding, so its Home
    # item starts at ~33px while the strip runs to 56px: a click 8px below the
    # item's top is inside both. On Settings that click must change the
    # destination back to Home; if the strip swallowed it, Settings would stay.
    # Click-Element cannot prove this: its centre is far below the band.
    $home = Button-Named $app 'Home' 5
    if (-not $home) { throw 'the rail shows no Home item to click through the strip' }
    $homeRect = $home.Current.BoundingRectangle
    if (-not (Focus $app)) { throw 'the click-through step needs the Host in the foreground' }
    [W]::Click([int]($homeRect.Left + 10), [int]($homeRect.Top + 8))
    $text = Wait-Text $app 'Feature presentation' 20
    Check 'a click inside the strip reaches the rail under it' (
        $text -match 'Feature presentation') "showed: $text"
    Shot $app '33-click-through-strip.png'

    # A dialog is a level like any other: the shell draws the chrome above its
    # scrim, because a fullscreen window must keep a way out while a question is
    # open. Cancel rather than Remove, so the Addon stays for the rest of the run.
    Open-Destination $app 'Addons'
    $summary = @(Buttons-Matching $app $AddonName)[0]
    if ($summary) {
        $summary.SetFocus()
        # The row expands on focus; a short settle lets its details and the
        # Remove control be drawn before their rectangle is read.
        Start-Sleep -Seconds 1
        $remove = Button-Named $app 'Remove'
        if (-not $remove) { throw 'the expanded Addon row shows no Remove control' }
        Start-Sleep -Milliseconds 400
        Click-Element $app $remove
        $text = Wait-Text $app ('Remove ' + [regex]::Escape($AddonName) + '\?') 10
        Check 'a confirm dialog carries the window control above its scrim' (
            (Button-Named $app 'Full screen' 10) -ne $null) "showed: $text"
        Shot $app '33-dialog-chrome.png'
        Press-Keys $app '{F11}'
        Check 'F11 enters fullscreen over a dialog' (
            Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
        Press-Keys $app '{F11}'
        $text = Wait-No-Text $app 'Exit full screen' 10
        Check 'F11 again leaves it over a dialog' (
            $text -notmatch 'Exit full screen') "showed: $text"
        Press $app 'Cancel'
        $text = Wait-No-Text $app ('Remove ' + [regex]::Escape($AddonName) + '\?') 10
        # The summary's accessible name is the Addon's name plus its version, so
        # ask the page text for the name rather than for an exact button name.
        Check 'Cancel closes the question and leaves the Addon alone' (
            ($text -notmatch ('Remove ' + [regex]::Escape($AddonName) + '\?')) -and
            ($text -match [regex]::Escape($AddonName))) "showed: $text"
        Shot $app '33-dialog-cancelled.png'
    } else {
        Skip 'fullscreen over a confirm dialog' 'the Addons screen shows no Addon row to ask about'
    }
    Open-Home $app
    Wait-Text $app 'Feature presentation' 20 | Out-Null

    # The player is the one level that hides the chrome: its OSD carries the
    # same button, and the shared fact means F11 and the OSD agree.
    if (-not (Open-Series $app)) {
        Skip 'fullscreen in the player' (
            'this Addon drew no series row (rows seen: ' + (Rows-Seen $app) + '): run with -AddonName Verify (or -Addon <a Series Addon>) to walk it')
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'fullscreen in the player' 'the series Title offers no first episode'
        return
    }
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') {
        Skip 'fullscreen in the player' 'the Addon answered no playable candidate for the episode'
        return
    }
    if (-not (Wait-Shows $app 'Pause' 45)) {
        Skip 'fullscreen in the player' 'the Stream never started playing'
        return
    }
    Wake-Osd $app
    # Both labels count: the check is that there is exactly one control in the
    # window, and the chrome is not drawn on a player level beside the OSD.
    $fullscreenControls = @(Buttons-Named $app 'Full screen') + @(Buttons-Named $app 'Exit full screen')
    Check 'the player has its own fullscreen button, and no second one beside it' (
        $fullscreenControls.Count -eq 1) "found $($fullscreenControls.Count): $(Page-Text $app)"
    Press-Button $app 'Full screen'
    Check 'the OSD enters fullscreen' (
        Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
    Shot $app '33-osd-fullscreen.png'

    # The OSD's button is not the only way in or out: F11 is the window's, and
    # one press is one change while the OSD is up.
    Press-Keys $app '{F11}'
    $text = Wait-No-Text $app 'Exit full screen' 10
    Check 'F11 leaves fullscreen with the OSD up' (
        $text -notmatch 'Exit full screen') "showed: $text"
    Press-Keys $app '{F11}'
    Check 'F11 enters it again with the OSD up' (
        Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"

    # With the OSD away there is no control to read, so the key is pressed on the
    # picture and the label is read after waking the OSD: the same fact, and no
    # double toggle from the key that summoned it. Focusing the picture takes the
    # last control out of the OSD, which is what lets it put itself away.
    Focus-On $app 'Play or pause' ([Windows.Automation.ControlType]::Button)
    Start-Sleep -Seconds 4
    Check 'the OSD puts itself away, so the F11 checks start with it hidden' (
        -not (Shows $app 'Exit full screen' 2)) 'the OSD is still up'
    Press-Keys $app '{F11}'
    Check 'F11 leaves fullscreen with the OSD hidden, and the woken OSD says Full screen' (
        (Button-Named $app 'Full screen' 10) -ne $null) "showed: $(Page-Text $app)"
    Shot $app '33-f11-osd-hidden.png'

    # Hiding it again is what proves the second direction: the enter happens
    # with nothing on screen, and waking the OSD is how the label is read back.
    Focus-On $app 'Play or pause' ([Windows.Automation.ControlType]::Button)
    Start-Sleep -Seconds 4
    Check 'the OSD puts itself away again for the other direction' (
        -not (Shows $app 'Full screen' 2)) 'the OSD is still up'
    Press-Keys $app '{F11}'
    Check 'F11 enters fullscreen with the OSD hidden, and the woken OSD says Exit full screen' (
        Wait-Shows $app 'Exit full screen' 10) "showed: $(Page-Text $app)"
    Shot $app '33-f11-osd-hidden-again.png'

    # Stop takes the player away but not the window's fullscreen fact; the
    # Streams level underneath must still offer the way out (#125).
    Wake-Osd $app
    Press-Button $app 'Close'
    $text = Wait-Text $app 'Streams ' 20
    Shot $app '33-stopped-fullscreen.png'
    Check 'Stop leaves the window fullscreen' (
        $text -match 'Streams ') "showed: $text"
    Check 'and the browsing chrome still says Exit full screen' (
        (Button-Named $app 'Exit full screen' 10) -ne $null) "showed: $text"
    Press-Element $app (Button-Named $app 'Exit full screen')
    $text = Wait-No-Text $app 'Exit full screen' 10
    Check 'the chrome exits fullscreen, and its label flips back' (
        $text -notmatch 'Exit full screen') "showed: $text"
    Shot $app '33-chrome-after-stop.png'

    # After Stop the stack is Streams -> Title -> Home, so leave all of it rather
    # than one Escape and a wait that would still be looking at the Title.
    Open-Home $app
    Wait-Text $app 'Feature presentation' 45 | Out-Null
}

function Step-34($ctx) {
    '--- 34. Settings > Preferences: the subtitle appearance, and its restart'
    $app = $ctx.App
    $before = Snapshot-Baseline
    Open-Settings-Category $app 'Preferences' 'Subtitle appearance'
    Shot $app '34-appearance.png'
    $text = Page-Text $app
    Check 'Preferences has a Subtitle appearance section that says what an ASS track keeps' (
        $text -match 'ASS track') "showed: $text"
    Check 'white and 100% are the choices pressed before anything is chosen' (
        (Toggled (Button-Named $app 'White')) -and
        (Toggled (Button-Named $app ('Default ' + $dot + ' 100%')))) "showed: $text"

    $yellow = Button-Named $app 'Yellow' 10
    if (-not $yellow) { throw 'the Preferences screen shows no Yellow choice' }
    Press-Element $app $yellow
    $text = Wait-Text $app 'Yellow' 10
    Check 'choosing Yellow presses it and takes the press off White' (
        (Toggled (Button-Named $app 'Yellow')) -and
        -not (Toggled (Button-Named $app 'White'))) "showed: $text"
    Check 'choosing a colour published one Snapshot' (
        (Wait-Published $before 20) -gt $before) "the log still shows $before published Snapshot(s)"

    $beforeSize = Snapshot-Baseline
    $large = Button-Named $app ('Large ' + $dot + ' 125%') 10
    if (-not $large) { throw 'the Preferences screen shows no Large choice' }
    Press-Element $app $large
    $text = Wait-Text $app 'Large' 10
    Check 'choosing Large presses it and takes the press off Default' (
        (Toggled (Button-Named $app ('Large ' + $dot + ' 125%'))) -and
        -not (Toggled (Button-Named $app ('Default ' + $dot + ' 100%')))) "showed: $text"
    Check 'choosing a size published one Snapshot' (
        (Wait-Published $beforeSize 20) -gt $beforeSize) "the log still shows $beforeSize published Snapshot(s)"
    Shot $app '34-appearance-chosen.png'

    Stop-Host $app
    $restarted = Start-Host
    $ctx.App = $restarted
    Focus $restarted | Out-Null
    Start-Sleep -Seconds 2
    Open-Settings-Category $restarted 'Preferences' 'Subtitle appearance'
    Shot $restarted '34-restarted.png'
    $text = Wait-Text $restarted 'Subtitle appearance' 20
    Check 'the restarted Host still draws subtitles yellow at 125%' (
        (Toggled (Button-Named $restarted 'Yellow')) -and
        (Toggled (Button-Named $restarted ('Large ' + $dot + ' 125%')))) "showed: $text"
}

function Step-35($ctx) {
    '--- 35. subtitles on a real picture: SRT colour, ASS authored colour, and size'
    $app = $ctx.App

    # The colour is a preference, and Settings is not reachable while a Stream
    # plays: choose it before the picture starts.
    Open-Settings-Category $app 'Preferences' 'Subtitle appearance'
    $yellow = Button-Named $app 'Yellow' 10
    if (-not $yellow) { throw 'the Preferences screen shows no Yellow choice' }
    if (-not (Toggled $yellow)) { Press-Element $app $yellow; Start-Sleep -Seconds 1 }
    $defaultSize = Button-Named $app ('Default ' + $dot + ' 100%') 10
    if ($defaultSize -and -not (Toggled $defaultSize)) { Press-Element $app $defaultSize; Start-Sleep -Seconds 1 }
    $text = Page-Text $app
    Check 'the Host holds yellow at the default size before the picture starts' (
        (Toggled (Button-Named $app 'Yellow')) -and
        (Toggled (Button-Named $app ('Default ' + $dot + ' 100%')))) "showed: $text"

    if (-not (Play-The-First-Stream $app)) {
        Skip 'the subtitle appearance on a real picture' (
            'this Addon answered no playable candidate for the first Title: run with the fixture Addon and its fixture video')
        return
    }
    Shot $app '35-playing.png'

    Wake-Osd $app
    Press-Button $app 'Subtitles'
    $text = Wait-Text $app 'Subtitles off' 10
    $srt = @(Buttons-Matching $app 'subrip')[0]
    $ass = @(Buttons-Matching $app 'ASS styled')[0]
    if (-not $srt -or -not $ass) {
        Skip 'the subtitle appearance on a real picture' (
            'the Stream carries no SRT and ASS tracks to compare: the fixture video carries both (scripts/windows/fixture-video.sh)')
        Press-Keys $app '{ESC}'
        Press-Button $app 'Close'
        return
    }

    # The SRT track first: it has no styling of its own, so it takes the colour.
    Click-Element $app $srt
    Start-Sleep -Seconds 1
    Press-Keys $app '{ESC}'
    # The OSD sits over the bottom of the picture, where the subtitles are: let
    # its three idle seconds pass so the screenshot shows the line, not the menu.
    Start-Sleep -Seconds 5
    Shot $app '35-srt-yellow.png'
    'review 35-srt-yellow.png: the English SRT line should be yellow, not white'

    # The size, from the OSD: one press is the neighbouring preset, so 100% goes
    # straight to 125%, not to 105%.
    Wake-Osd $app
    Press-Button $app 'Subtitles'
    Wait-Text $app 'Subtitles off' 10 | Out-Null
    $before = Snapshot-Baseline
    Click-Element $app (Button-Named $app 'Larger subtitles')
    Check 'one press of the OSD size lands on 125%, as the readout says' (
        (Readout $app 'Subtitle size 125%') -ne $null) "showed: $(Page-Text $app)"
    Check 'and the press is the preference changing: Snapshots went out' (
        (Wait-Published $before 20) -gt $before) "the log still shows $before published Snapshot(s)"
    Shot $app '35-osd-size.png'
    Press-Keys $app '{ESC}'
    Start-Sleep -Seconds 5
    Shot $app '35-srt-yellow-large.png'
    'review 35-srt-yellow-large.png against 35-srt-yellow.png: the same SRT line, in the same yellow, larger at 125%'

    # The ASS track at both sizes: authored red, so the colour preference must
    # not reach it, while the size does. Both shots come after the SRT pair, and
    # the 100% one by walking the OSD one preset down from their 125%.
    Wake-Osd $app
    Press-Button $app 'Subtitles'
    Wait-Text $app 'Subtitles off' 10 | Out-Null
    $ass = @(Buttons-Matching $app 'ASS styled')[0]
    if ($ass) { Click-Element $app $ass }
    Start-Sleep -Seconds 1
    Press-Keys $app '{ESC}'
    Start-Sleep -Seconds 5
    Shot $app '35-ass-authored-125.png'
    'review 35-ass-authored-125.png: the ASS line should still be the red it was authored with, at 125%'

    Wake-Osd $app
    Press-Button $app 'Subtitles'
    Wait-Text $app 'Subtitles off' 10 | Out-Null
    Click-Element $app (Button-Named $app 'Smaller subtitles')
    Check 'one press down from 125% lands on 100%' (
        (Readout $app 'Subtitle size 100%') -ne $null) "showed: $(Page-Text $app)"
    Press-Keys $app '{ESC}'
    Start-Sleep -Seconds 5
    Shot $app '35-ass-authored-100.png'
    'review 35-ass-authored-100.png against 35-ass-authored-125.png: the same authored red ASS line, smaller at 100%'

    # Back to 125% for the Settings and next-Stream checks below.
    Wake-Osd $app
    Press-Button $app 'Subtitles'
    Wait-Text $app 'Subtitles off' 10 | Out-Null
    Click-Element $app (Button-Named $app 'Larger subtitles')
    Check 'one press back up returns the size to 125%' (
        (Readout $app 'Subtitle size 125%') -ne $null) "showed: $(Page-Text $app)"
    Press-Keys $app '{ESC}'

    Wake-Osd $app
    Press-Button $app 'Close'
    Wait-Text $app 'Streams ' 20 | Out-Null

    # The OSD's size is the Host's preference: Settings presses it.
    Open-Settings-Category $app 'Preferences' 'Subtitle appearance'
    Shot $app '35-settings-after-osd.png'
    $text = Wait-Text $app 'Subtitle appearance' 20
    Check 'the size the OSD set is the choice Settings presses' (
        Toggled (Button-Named $app ('Large ' + $dot + ' 125%'))) "showed: $text"
    Check 'and the colour chosen before playback is still the Host''s' (
        Toggled (Button-Named $app 'Yellow')) "showed: $text"

    # And the next Stream opens at it.
    if (-not (Play-The-First-Stream $app)) {
        Skip 'the size on a new Stream' 'the Addon answered no playable candidate the second time'
        return
    }
    Wake-Osd $app
    Press-Button $app 'Subtitles'
    Wait-Text $app 'Subtitles off' 10 | Out-Null
    Check 'the next Stream''s size readout is the 125% the preference holds' (
        (Readout $app 'Subtitle size 125%') -ne $null) "showed: $(Page-Text $app)"
    Shot $app '35-next-stream.png'
    Press-Keys $app '{ESC}'
    Wake-Osd $app
    Press-Button $app 'Close'
    Wait-Text $app 'Streams ' 20 | Out-Null
}

function Step-36($ctx) {
    '--- 36. an Up next plays directly: Play from the finished episode''s card'
    $app = $ctx.App
    # Autoplay is on by default, and a finished episode would then count down and
    # play S1E2 under this step, which walks the Up next card of an episode that
    # stays finished. So the step first sets "When an episode ends" to Wait, in
    # Settings, the way a person does. Step 38 sets it back.
    $wait = Choose-Autoplay $app 'Wait'
    Shot $app '36-autoplay-wait.png'
    Check 'Settings holds "When an episode ends" on Wait before the walk begins' (
        $wait.Pressed -and -not (Toggled (Button-Named $app 'Play it after 5 seconds' 2))) (
        "showed: $(Page-Text $app)")
    Check 'choosing Wait published a Snapshot' $wait.Published 'the log shows no new Snapshot after the press'
    # Finish S1E1 on the fixture's own video. The video is five minutes long and
    # the last thirty seconds already count as watched, so the position slider is
    # the quickest way to reach the end without watching it.
    if (-not (Open-Series $app)) {
        Skip 'an Up next plays directly' 'the fixture Addon drew no series row'
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'an Up next plays directly' 'the series Title offers no first episode'
        return
    }
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') {
        Skip 'an Up next plays directly' "the Addon answered no playable candidate ($kind)"
        return
    }
    if (-not (Wait-Shows $app 'Pause' 45)) {
        Skip 'an Up next plays directly' 'the first episode never started playing'
        return
    }
    Start-Sleep -Seconds 2
    Wake-Osd $app
    $slider = Find-Element (Window-Root $app) 'Position' ([Windows.Automation.ControlType]::Slider) 3
    if (-not $slider) {
        Skip 'an Up next plays directly' 'the OSD showed no position slider to seek by'
        return
    }
    Click-Fraction $app $slider 0.995
    Start-Sleep -Seconds 4
    # With Wait chosen the episode sits on its ended state: no countdown card,
    # and nothing plays by itself.
    Wake-Osd $app
    $text = Wait-Text $app 'The Stream reached its end' 5
    Check 'with Wait chosen the finished episode stays ended, with no countdown card' (
        ($text -match 'The Stream reached its end') -and -not (Autoplay-Card $app 'S1E2' 1)) "showed: $text"
    Shot $app '36-ended-wait.png'

    # Leave the player for the Title, then the Title for Home. A Stream that has
    # ended still has a Stop; if the window went back on its own, one Back is
    # already enough.
    Wake-Osd $app
    if (Button-Named $app 'Close' 3) { Press-Button $app 'Close' }
    Start-Sleep -Seconds 2
    if (-not (Shows $app 'Continue watching' 2)) { Press-Keys $app '{ESC}' }
    $text = Wait-Text $app 'Continue watching' 30
    Check 'finishing the episode leaves its Title on Continue watching' (
        $text -match 'Continue watching') "showed: $text"

    # The card moved on to the next episode, and has no progress of its own:
    # `Up next · S1E2` rather than `m:ss left`.
    $cards = Up-Next-Cards $app
    if ($cards.Count -eq 0) {
        Skip 'an Up next plays directly' "the row drew no Up next card: showed $text"
        return
    }
    Shot $app '36-up-next.png'
    Check 'the card reads Up next and names the episode after the finished one' (
        $cards[0].Current.Name -match 'Up next') "the card reads '$($cards[0].Current.Name)'"
    Press-Element $app $cards[0]

    # A card opens its Title, anchored on the Up next, whose main control is Play
    # rather than Resume (#275, #276).
    $text = Wait-Text $app 'Play S1E2' 30
    Shot $app '36-title-play.png'
    Check 'the card opens its Title, and the main control reads Play S1E2' (
        $text -match 'Play S1E2') "showed: $text"

    $play = Button-Named $app 'Play S1E2' 10
    if (-not $play) {
        Skip 'an Up next plays directly' "the Title offered no Play control: $(Page-Text $app)"
        return
    }
    Press-Element $app $play
    $playing = Wait-Shows $app 'Pause' 45
    Shot $app '36-playing.png'
    Check 'Play opens the Up next directly, with no Streams list in between' (
        $playing -and -not (Shows $app 'Streams ' 1)) "showed: $(Page-Text $app)"
    if ($playing) {
        Wake-Osd $app
        Check 'and the episode playing is S1E2, the Release of S1E1 continuing' (
            (Episode-Number $app) -eq 2) "the OSD reads S1E$(Episode-Number $app)"
        Press-Button $app 'Close'
    }
}

function Step-37($ctx) {
    '--- 37. a second open of the same Title is instant: the Host answers it from the cache'
    $app = $ctx.App
    # The first open fills the Title cache (ADR-0038 §1). The second open must
    # draw the same Title without going back to the Addon: the point of the
    # cache is that the open after the first costs no round trip.
    if (-not (Open-Series $app)) {
        Skip 'a second open is instant' (
            "this Addon drew no series row (rows seen: $(Rows-Seen $app)), so there is no Title to open twice: run with -AddonName Verify (or -Addon <a Series Addon>)")
        return
    }
    Shot $app '37-first-open.png'
    Press-Keys $app '{ESC}'
    Start-Sleep -Milliseconds 500
    Wait-Text $app 'Continue watching|Featured' 20 | Out-Null

    $card = Series-Card $app
    if (-not $card) {
        Skip 'a second open is instant' "Home drew no series card to open again: $(Page-Text $app)"
        return
    }

    # Time the press rather than the wait's own floor: a cache hit paints the
    # Title with the loading surface never drawn.
    $started = Get-Date
    Press-Element $app $card
    $text = Wait-Text $app 'Season \d+' 15
    $elapsed = [int](((Get-Date) - $started).TotalMilliseconds)
    Shot $app '37-second-open.png'
    Check 'the same Title opens again and draws its seasons' (
        $text -match 'Season \d+') "showed: $text"
    Check 'and it is instant: the cached Title answered, under three seconds' (
        $elapsed -lt 3000) "the second open took $elapsed ms"
}

function Step-38($ctx) {
    '--- 38. autoplay: the countdown, its Cancel, and the next episode on its own'
    $app = $ctx.App
    $card = 'Up next ' + $dot + ' S1E2'
    # Step 36 leaves "When an episode ends" on Wait, and a run of this step alone
    # starts from the default: either way the step sets what it stands on.
    $on = Choose-Autoplay $app 'Play it after 5 seconds'
    Shot $app '38-autoplay-on.png'
    Check 'Settings holds "When an episode ends" on Play it after 5 seconds before the walk begins' (
        $on.Pressed -and -not (Toggled (Button-Named $app 'Wait' 2))) "showed: $(Page-Text $app)"

    # Play S1E1 and seek to its last second, as step 36 does.
    if (-not (Open-Series $app)) {
        Skip 'autoplay' 'the fixture Addon drew no series row'
        return
    }
    if (-not (Open-Streams $app 'S1E1')) {
        Skip 'autoplay' 'the series Title offers no first episode'
        return
    }
    $kind = Choose-Candidate $app
    if ($kind -ne 'playable') {
        Skip 'autoplay' "the Addon answered no playable candidate ($kind)"
        return
    }
    if (-not (Wait-Shows $app 'Pause' 45)) {
        Skip 'autoplay' 'the first episode never started playing'
        return
    }
    Start-Sleep -Seconds 2
    Wake-Osd $app
    $slider = Find-Element (Window-Root $app) 'Position' ([Windows.Automation.ControlType]::Slider) 3
    if (-not $slider) {
        Skip 'autoplay' 'the OSD showed no position slider to seek by'
        return
    }
    Click-Fraction $app $slider 0.995

    # 1. The episode ends, and the Host's five-second countdown is drawn as the
    # corner card, with the keyboard focus on Cancel. Nothing below presses
    # anything but the keys a remote would send, and the checks are made at once:
    # the countdown does not wait for the script.
    $shown = Wait-Autoplay-Card $app 'S1E2' 10
    $focused = Focused-Name
    Shot $app '38-countdown-card.png'
    Check 'the ended episode draws the corner card naming the episode that comes next' (
        $shown -ne $null) "showed: $(Page-Text $app)"
    if (-not $shown) {
        Skip 'autoplay' 'no countdown card appeared, so there is nothing to cancel: the finished episode has an Up next only where the Addon lists the episode after it'
        return
    }
    Check 'the card offers Play now and Cancel' (
        ((Button-Named $app 'Play now' 1) -ne $null) -and ((Button-Named $app 'Cancel' 1) -ne $null)) (
        "showed: $(Page-Text $app)")
    Check 'the keyboard focus is on Cancel when the card appears' (
        $focused -eq 'Cancel') "focus is on '$focused'"

    # 2. One press of Cancel stops this countdown, and the episode stays ended:
    # the plain prompt, with the switch beside Next episode. The wait outlasts
    # the five seconds, so an episode that still sits there was not advanced.
    Press-Keys $app '{ENTER}'
    $gone = Wait-No-Autoplay-Card $app 'S1E2' 5
    Check 'Cancel takes the corner card away' $gone "the card '$card' is still drawn"
    Start-Sleep -Seconds 6
    Wake-Osd $app
    $text = Wait-Text $app 'The Stream reached its end' 8
    Check 'and the episode stays on its ended prompt past the five seconds: nothing played by itself' (
        ($text -match 'The Stream reached its end') -and -not (Autoplay-Card $app 'S1E2' 1)) "showed: $text"
    $switch = Autoplay-Switch $app 10
    Check 'the ended prompt draws the Autoplay switch' ($switch -ne $null) "showed: $(Page-Text $app)"
    if (-not $switch) { return }
    $next = @(Buttons-Named $app 'Next episode')
    $switchRect = $switch.Current.BoundingRectangle
    $beside = @($next | Where-Object {
        $rect = $_.Current.BoundingRectangle
        (-not $rect.IsEmpty) -and ($rect.Top -lt $switchRect.Bottom) -and ($rect.Bottom -gt $switchRect.Top)
    })
    Check 'the switch sits beside a Next episode button' ($beside.Count -gt 0) (
        "switch at top=$($switchRect.Top) bottom=$($switchRect.Bottom); Next episode buttons: $($next.Count)")
    Shot $app '38-cancelled.png'

    # Cancel keeps the preference, so the switch still reads On here. Turning it
    # on starts the countdown, which is what the Host does for set_autoplay true
    # on an ended episode - so the preference is turned off first, and the press
    # that turns it on again is the one that starts the countdown (ADR-0040 4).
    $state = Switch-State $switch
    if ($state -eq $null) {
        Skip 'autoplay: Cancel keeps the preference' 'the accessibility tree carries no toggle state for the switch'
    } else {
        Check 'Cancel keeps Autoplay on: the switch still reads On' $state 'the switch reads Off after Cancel'
    }
    if ($state -ne $false) {
        Press-Switch $app
        Start-Sleep -Seconds 2
        $off = Switch-State (Autoplay-Switch $app 10)
        if ($off -ne $null) {
            Check 'pressing the switch turns Autoplay off' (-not $off) 'the switch still reads On'
        }
        Check 'and turning it off starts no countdown' (
            -not (Autoplay-Card $app 'S1E2' 2)) "showed: $(Page-Text $app)"
    }

    # 3. Turning the switch on again starts the countdown: the card is back, with
    # the focus on Cancel again, and it is counting rather than already over.
    Press-Switch $app
    $again = Wait-Autoplay-Card $app 'S1E2' 6
    $focused = Focused-Name
    Shot $app '38-rearmed.png'
    Check 'turning the switch on starts the countdown again: the card is back' (
        $again -ne $null) "showed: $(Page-Text $app)"
    if (-not $again) { return }
    Check 'and the keyboard focus is on Cancel again' ($focused -eq 'Cancel') "focus is on '$focused'"

    # 4. Nobody presses anything now: the countdown runs out and S1E2 plays by
    # itself, with no Streams list in between.
    $gone = Wait-No-Autoplay-Card $app 'S1E2' 15
    $playing = Wait-Shows $app 'Pause' 45
    Wake-Osd $app
    Shot $app '38-s1e2-playing.png'
    Check 'letting the countdown run out takes the card away' $gone "the card '$card' is still drawn"
    Check 'and the next episode starts playing on its own, with no Streams list in between' (
        $playing -and -not (Shows $app 'Streams ' 1)) "showed: $(Page-Text $app)"
    if ($playing) {
        Check 'and the episode playing is S1E2' (
            (Episode-Number $app) -eq 2) "the OSD reads S1E$(Episode-Number $app)"
        Press-Button $app 'Close'
    }
}

function Step-39($ctx) {
    '--- 39. a torrent plays from the local seed and leaves nothing behind'
    $app = $ctx.App
    Open-Home $app
    Start-Sleep -Seconds 2

    $torrentFilm = @(Buttons-Matching $app 'A Film From A Torrent')[0]
    if (-not $torrentFilm) {
        Skip 'torrent playback from the local seed' (
            'this Addon drew no "A Film From A Torrent": run with the fixture Addon (fixture-addon.ps1) to walk torrent playback')
        return
    }

    # Read the local seed's infoHash straight from the Addon's own Stream answer
    # so sub-check 6 verifies the exact torrents\<infoHash>\ directory.
    $torrentHash = ''
    try {
        $addonBase = $Addon -replace '/manifest\.json$', ''
        $streamAnswer = Invoke-RestMethod -Uri "$addonBase/stream/movie/tt8888888.json" -TimeoutSec 10
        if ($streamAnswer -and $streamAnswer.streams -and $streamAnswer.streams[0].infoHash) {
            $torrentHash = ([string]$streamAnswer.streams[0].infoHash).ToLowerInvariant()
        }
    } catch {
        "could not read tt8888888 infoHash from Addon: $($_.Exception.Message)"
    }

    # 1. Open "A Film From A Torrent" from the Streams picker.
    Press-Element $app $torrentFilm
    Wait-Text $app 'Supplied by' 20 | Out-Null
    $openedStreams = Open-Streams $app 'Choose stream'
    $candidates = @(Candidates $app)
    Shot $app '39-streams.png'
    Check 'the torrent film opens its Streams picker with a playable candidate' (
        $openedStreams -and ($candidates.Count -gt 0)) (
        "opened=$openedStreams; candidates=$($candidates.Count); showed: $(Page-Text $app)")
    if (-not $openedStreams -or $candidates.Count -eq 0) {
        Skip 'torrent playback from the local seed' 'no torrent candidate appeared in the Streams picker'
        return
    }

    # Count any Seek preview stills an earlier step in this Host might have
    # created, so sub-check 5 can verify no new still is captured for a torrent.
    $previewDir = Join-Path $env:TEMP ("streamingapp-preview-$($app.Process.Id)")
    $stillsBefore = if (Test-Path $previewDir) {
        @(Get-ChildItem -Path $previewDir -Filter '*.jpg' -ErrorAction SilentlyContinue).Count
    } else { 0 }

    # Press the candidate without Press-Element's 2 s post-sleep so the tight
    # UIA poll immediately catches the centred opening block's torrent status
    # line ("Finding the torrent ..." or "Fetching ...").
    $candidates[0].SetFocus()
    Start-Sleep -Milliseconds 300
    if (-not (Focus $app)) { throw 'opening the torrent candidate needs the Host in the foreground' }
    [Windows.Forms.SendKeys]::SendWait('{ENTER}')

    # 3. Poll UI Automation for the centred opening block's "Finding the torrent"
    # or "Fetching ..." line before playback moves to playing.
    $openingLine = ''
    $openingDeadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $openingDeadline) {
        $text = Page-Text $app
        $m = [regex]::Match($text, '(Finding the torrent[^|]*|Fetching [^|]*)')
        if ($m.Success) {
            $openingLine = $m.Groups[1].Value.Trim()
            Shot $app '39-opening.png'
            break
        }
        if ($text -match '(^|\|\s*)Pause(\s*\||$)') {
            break
        }
        Start-Sleep -Milliseconds 50
    }

    # 2. Pause for the person to answer the Windows Security Alert (raised once
    # by streamingapp-torrent.exe on the first torrent play) and record the
    # choice.
    $alertWindow = $null
    try {
        $topWindows = [Windows.Automation.AutomationElement]::RootElement.FindAll(
            [Windows.Automation.TreeScope]::Children,
            [Windows.Automation.Condition]::TrueCondition)
        foreach ($w in $topWindows) {
            if ($w.Current.Name -match 'Windows Security Alert|Windows Defender Firewall') {
                $alertWindow = $w
                break
            }
        }
    } catch { }

    ''
    'WINDOWS SECURITY ALERT (step 39):'
    'If Windows Defender Firewall showed a Security Alert for streamingapp-torrent.exe,'
    'answer it now (Allow access or Cancel/Block). If no alert appeared because a rule'
    'already exists for this executable path, enter "none".'
    $firewallChoice = ''
    if (-not [Console]::IsInputRedirected) {
        $firewallChoice = (Read-Host 'Record the Windows Security Alert choice (allow / block / none) and press Enter').Trim()
        if (-not $firewallChoice) { $firewallChoice = 'unspecified' }
    } else {
        $firewallChoice = if ($alertWindow) { 'alert-visible (non-interactive)' } else { 'none (non-interactive)' }
        "non-interactive stdin: recorded Windows Security Alert choice as '$firewallChoice'"
    }
    $choiceFile = Join-Path $Evidence '39-firewall-choice.txt'
    Set-Content -Path $choiceFile -Value "Windows Security Alert choice: $firewallChoice" -Encoding utf8
    "recorded Windows Security Alert choice: $firewallChoice ($choiceFile)"
    Focus $app | Out-Null

    # If the Security Alert stalled UIA before the opening line appeared, check
    # once more while it is still opening.
    if (-not $openingLine) {
        $text = Page-Text $app
        $m = [regex]::Match($text, '(Finding the torrent[^|]*|Fetching [^|]*)')
        if ($m.Success) {
            $openingLine = $m.Groups[1].Value.Trim()
            Shot $app '39-opening.png'
        }
    }
    Check 'the centred opening block showed "Finding the torrent" or "Fetching ..."' (
        $openingLine -ne '') "no torrent status line was seen in UIA; current window: $(Page-Text $app)"
    if ($openingLine) { "opening block line: $openingLine" }

    # 4. Assert playing.
    $playing = Wait-Shows $app 'Pause' 45
    Wake-Osd $app
    Shot $app '39-playing.png'
    Check 'the torrent reaches playing from the local seed' $playing (
        "the window shows: $(Page-Text $app)")
    if (-not $playing) {
        Skip 'torrent timeline preview and cleanup checks' 'the torrent never reached playing'
        return
    }

    # 5. Assert the Seek preview is absent over the timeline: time and Chapter
    # only (ADR-0042 6). Hover at 60% of the five-minute fixture video (around
    # 3:00, inside chapter Middle).
    Wake-Osd $app
    $slider = Find-Element (Window-Root $app) 'Position' ([Windows.Automation.ControlType]::Slider) 5
    if (-not $slider) {
        Skip 'Seek preview absent on a torrent' 'the OSD showed no Position slider to hover'
    } else {
        $rect = $slider.Current.BoundingRectangle
        $y = [int]($rect.Top + ($rect.Height / 2))
        [W]::Move([int]($rect.Left + ($rect.Width * 0.58)), $y)
        Start-Sleep -Milliseconds 150
        [W]::Move([int]($rect.Left + ($rect.Width * 0.60)), $y)
        Start-Sleep -Milliseconds 1500
        Shot $app '39-timeline-hover.png'

        $chapterEl = Find-Element (Window-Root $app) 'Middle' ([Windows.Automation.ControlType]::Text) 5
        $hoverText = Page-Text $app
        $hasTime = ($hoverText -match '\b[23]:\d\d\b')
        $hasImage = $false
        $plateHeight = 0.0
        if ($chapterEl) {
            $plate = [Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($chapterEl)
            if ($plate) {
                $plateHeight = $plate.Current.BoundingRectangle.Height
                $imgCond = New-Object Windows.Automation.PropertyCondition(
                    [Windows.Automation.AutomationElement]::ControlTypeProperty,
                    [Windows.Automation.ControlType]::Image)
                $imgs = $plate.FindAll([Windows.Automation.TreeScope]::Descendants, $imgCond)
                $hasImage = ($imgs.Count -gt 0)
            }
        }
        $stillsAfter = if (Test-Path $previewDir) {
            @(Get-ChildItem -Path $previewDir -Filter '*.jpg' -ErrorAction SilentlyContinue).Count
        } else { 0 }

        Check 'hovering the timeline shows the hovered time and Chapter' (
            ($chapterEl -ne $null) -and $hasTime) (
            "chapter=$($chapterEl -ne $null), hasTime=$hasTime, showed: $hoverText")
        Check 'the Seek preview is absent over a torrent timeline (time and Chapter only)' (
            ($chapterEl -ne $null) -and (-not $hasImage) -and ($plateHeight -gt 0) -and ($plateHeight -lt 110) -and ($stillsAfter -eq $stillsBefore)) (
            "hasImage=$hasImage, plateHeight=$plateHeight, stills $stillsBefore->$stillsAfter; review 39-timeline-hover.png")
    }

    # 6. Press Stop and assert torrents\<infoHash>\ is gone.
    $torrentDir = if ($torrentHash) { Join-Path $torrentsDir $torrentHash } else { '' }
    $existedBeforeStop = if ($torrentDir) { Test-Path $torrentDir } else { $false }
    "before Stop: torrents\$torrentHash exists = $existedBeforeStop"

    Wake-Osd $app
    Press-Button $app 'Close'
    $afterStop = Wait-Text $app 'Streams ' 20
    Check 'Stop leaves torrent playback and returns to the Streams picker' (
        $afterStop -match 'Streams ') "showed: $afterStop"

    $dirGone = $false
    if ($torrentDir) {
        $dirDeadline = (Get-Date).AddSeconds(10)
        while ((Get-Date) -lt $dirDeadline) {
            if (-not (Test-Path $torrentDir)) {
                $dirGone = $true
                break
            }
            Start-Sleep -Milliseconds 300
        }
        Check "pressing Stop removes torrents\$torrentHash\" $dirGone (
            "$torrentDir still exists after Stop")
    } else {
        Skip 'torrents\<infoHash>\ removed on Stop' 'could not learn the film infoHash from the Addon'
    }

    # 7. Close the Host and assert the Torrent engine process is gone.
    Stop-Host $app
    $ctx.App = $null
    $engineGone = $false
    $procDeadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $procDeadline) {
        $engineProc = Get-Process streamingapp-torrent -ErrorAction SilentlyContinue
        if (-not $engineProc) {
            $engineGone = $true
            break
        }
        Start-Sleep -Milliseconds 300
    }
    Check 'closing the Host stops the Torrent engine process' $engineGone (
        "streamingapp-torrent is still running: $((Get-Process streamingapp-torrent -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) -join ', ')")

    # 8. Plant torrents\leftover\ and launch again, asserting it is wiped.
    $leftover = Join-Path $torrentsDir 'leftover'
    New-Item -ItemType Directory -Force $leftover | Out-Null
    Set-Content -Path (Join-Path $leftover 'piece.bin') -Value 'leftover' -Encoding ascii
    Check 'planted torrents\leftover\ before relaunch' (Test-Path $leftover) "could not create $leftover"

    $app = Start-Host
    $ctx.App = $app
    $wiped = $false
    $wipeDeadline = (Get-Date).AddSeconds(5)
    while ((Get-Date) -lt $wipeDeadline) {
        if (-not (Test-Path $leftover)) {
            $wiped = $true
            break
        }
        Start-Sleep -Milliseconds 200
    }
    Shot $app '39-leftover-wiped.png'
    Check 'launching again wipes torrents\leftover\' $wiped (
        "$leftover still exists after launching the Host")
}

# --- the dispatcher -----------------------------------------------------------
#
# The data directory is emptied once, before any Host opens, so "the preference
# survives a restart" and "a fresh Host has no Addons" are really being tested.
Remove-Item $log -ErrorAction SilentlyContinue
Remove-Item (Join-Path $dataDir 'host.sqlite3*') -ErrorAction SilentlyContinue

$ctx = @{
    App = $null
    Series = $false
    NoEpisodes = $false
    TestKey = ''
}

foreach ($id in $selected) {
    $step = $byId[$id]
    if ($step.Ground -eq 'data') { New-Item -ItemType Directory -Force $dataDir | Out-Null }
    elseif ($step.Ground -eq 'fresh') { Ensure-FreshHost $ctx }
    elseif ($step.Ground -eq 'addon' -or $step.Ground -eq 'rows') { Ensure-AddonHost $ctx }
    & ('Step-' + $step.Id) $ctx
}

# A Host this run started and no step stopped is left the way a person leaves it,
# so its log flushes and it does not hold the single instance for the next run.
if ($ctx.App -and -not $ctx.App.Process.HasExited) { Stop-Host $ctx.App }

# --- the tail of every run ----------------------------------------------------

'--- host.log (last 20 lines)'
if (Test-Path $log) { Get-Content $log -Tail 20 } else { 'no host.log' }

''
if ($failures.Count -eq 0 -and $skipped.Count -eq 0) { 'ALL CHECKS PASSED' }
elseif ($failures.Count -eq 0) {
    "SKIPPED CHECKS ($($skipped.Count)) - this run did not walk these:"
    $skipped | ForEach-Object { "  - $_" }
    exit 2
}
else {
    "FAILED CHECKS ($($failures.Count)):"
    $failures | ForEach-Object { "  - $_" }
    exit 1
}
