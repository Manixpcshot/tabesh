# End-to-end check of the built app on Windows, without the real games:
# fake installs -> cards say "Ready"; a fake GTA5.exe -> "Running" and the
# overlay appears over it without taking focus or clicks; the hotkey and the
# custom title bar buttons work; and the app updates itself from the real
# releases (portable and installed). Meant for CI runners:
# it writes to HKCU and the Tabesh settings folder.
param(
    [Parameter(Mandatory)] [string] $Portable,
    [Parameter(Mandatory)] [string] $Setup
)
$ErrorActionPreference = 'Stop'
# An annotation, so a failure can be read without the full log.
trap { Write-Host "::error::line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"; break }
$work = Join-Path $env:TEMP 'tabesh-smoke'
$shots = New-Item -ItemType Directory -Force smoke
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue

function New-File([string] $path, [string] $content = '') {
    New-Item -ItemType File -Force -Path $path -Value $content | Out-Null
}

# A Steam library containing GTA V.
$steam = Join-Path $work 'Steam'
New-File "$steam\steamapps\appmanifest_271590.acf" '"installdir" "Grand Theft Auto V"'
New-File "$steam\steamapps\common\Grand Theft Auto V\GTA5.exe"
# And Red Dead Redemption 2.
New-File "$steam\steamapps\appmanifest_1174180.acf" '"installdir" "Red Dead Redemption 2"'
New-File "$steam\steamapps\common\Red Dead Redemption 2\RDR2.exe"
New-Item -Force HKCU:\Software\Valve\Steam | Out-Null
Set-ItemProperty HKCU:\Software\Valve\Steam -Name SteamPath -Value $steam

# The official Minecraft launcher with one downloaded version.
New-File "$work\pf86\Minecraft Launcher\MinecraftLauncher.exe"
New-File "$work\appdata\.minecraft\versions\1.21.4\1.21.4.jar"

# Brotato outside any store, located by hand.
New-File "$work\Portable\Brotato\Brotato.exe"
New-File "$work\appdata\Brotato\user\save.json" 'before cheats'
# And Muck.
New-File "$steam\steamapps\appmanifest_1625450.acf" '"installdir" "Muck"'
New-File "$steam\steamapps\common\Muck\Muck.exe"
# A Unity game that was left in exclusive full screen, as Muck starts out.
New-File "$steam\steamapps\common\Muck\Muck_Data\app.info" "TabeshTest`nMuck"
$muckKey = 'HKCU:\Software\TabeshTest\Muck'
Remove-Item -Recurse -Force $muckKey -ErrorAction SilentlyContinue
New-Item -Force $muckKey | Out-Null
$save = [Text.Encoding]::UTF8.GetBytes("<PlayerSave><fullscreenMode>0</fullscreenMode></PlayerSave>`0")
New-ItemProperty $muckKey -Name 'save_h2088338340' -PropertyType Binary -Value $save | Out-Null
# And CS2 in Steam.
New-File "$steam\steamapps\appmanifest_730.acf" '"installdir" "Counter-Strike Global Offensive"'
New-File "$steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"

# Overlay already switched on for GTA V, with every widget.
$config = Join-Path $env:APPDATA 'io.github.manixpcshot.tabesh'
$settings = @{
    # Nothing is installed behind the test's back.
    preferences = @{ check_updates = $false; auto_rtss = $false; close_to_tray = $false }
    overlays = @{
        'brotato' = @{ enabled = $true }
        'gta-v' = @{ enabled = $true; corner = 'top-right'; widgets = @('fps', 'low', 'frametime', 'cpu', 'gpu', 'vram', 'ram', 'cache', 'game', 'network', 'session', 'clock') }
        # Text only, at a dragged spot: top centre.
        'rdr2' = @{ enabled = $true; show_background = $false; border = $true; font = 'Consolas'; free = @(500, 0); widgets = @('fps', 'cpu', 'clock') }
    }
    game_paths = @{ brotato = "$work\Portable\Brotato" }
}
New-File "$config\settings.json" ($settings | ConvertTo-Json -Depth 5)

# RDR2's display settings, set to exclusive full screen.
$rdr2Settings = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Rockstar Games\Red Dead Redemption 2\Settings\system.xml'
New-File $rdr2Settings '<video><windowed value="0" /></video>'

# A stand-in game: a borderless window from an executable called GTA5.exe that
# presents Direct3D frames (on the software rasteriser, as runners have no GPU).
$gameDir = New-Item -ItemType Directory -Force "$work\fake"
Set-Content "$gameDir\game.cs" @'
using System; using System.Drawing; using System.Windows.Forms; using System.Runtime.InteropServices;
class Game : Form {
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [StructLayout(LayoutKind.Sequential)] struct SwapChain {
        public uint Width, Height, Numerator, Denominator, Format, Scanline, Scaling, Count, Quality, Usage, Buffers;
        public IntPtr Window; public int Windowed; public uint Effect, Flags;
    }
    [DllImport("d3d11.dll")] static extern int D3D11CreateDeviceAndSwapChain(IntPtr adapter, int driver,
        IntPtr software, uint flags, IntPtr levels, uint count, uint sdk, ref SwapChain description,
        out IntPtr chain, out IntPtr device, out int level, out IntPtr context);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int Present(IntPtr self, uint sync, uint flags);
    // What a game would receive from the keyboard.
    protected override void OnKeyPress(KeyPressEventArgs e) {
        base.OnKeyPress(e);
        System.IO.File.AppendAllText(Application.ExecutablePath + ".typed", e.KeyChar.ToString());
    }
    void StartFrames() {
        var description = new SwapChain { Format = 28, Count = 1, Usage = 0x20, Buffers = 1, Window = Handle, Windowed = 1 };
        IntPtr chain, device, context; int level;
        // 5 is the WARP driver, 7 the SDK version.
        Marshal.ThrowExceptionForHR(D3D11CreateDeviceAndSwapChain(IntPtr.Zero, 5, IntPtr.Zero, 0, IntPtr.Zero,
            0, 7, ref description, out chain, out device, out level, out context));
        // Present is the ninth method of IDXGISwapChain.
        var present = (Present)Marshal.GetDelegateForFunctionPointer(
            Marshal.ReadIntPtr(Marshal.ReadIntPtr(chain), 8 * IntPtr.Size), typeof(Present));
        var timer = new Timer { Interval = 15 };
        timer.Tick += delegate { present(chain, 0, 0); };
        timer.Start();
    }
    protected override void OnShown(EventArgs e) {
        base.OnShown(e);
        // Windows only lets the "last input" process take focus; tap Alt first.
        keybd_event(0x12, 0, 0, UIntPtr.Zero); keybd_event(0x12, 0, 2, UIntPtr.Zero);
        SetForegroundWindow(Handle);
        StartFrames();
    }
    [STAThread] static void Main() {
        SetProcessDPIAware();
        var game = new Game { Text = "Fake game", FormBorderStyle = FormBorderStyle.None,
            StartPosition = FormStartPosition.Manual, Bounds = Screen.PrimaryScreen.Bounds,
            BackColor = Color.FromArgb(40, 90, 120) };
        // A copy under this name stands in for a game left in a window.
        if (Application.ExecutablePath.EndsWith("RDR2.exe")) {
            game.FormBorderStyle = FormBorderStyle.Sizable;
            game.Bounds = new Rectangle(60, 60, 800, 600);
        }
        Application.Run(game);
    }
}
'@
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
& $csc /nologo /target:winexe /out:"$gameDir\GTA5.exe" /r:System.Windows.Forms.dll /r:System.Drawing.dll "$gameDir\game.cs"
if ($LASTEXITCODE) { throw 'Could not compile the fake game.' }
Copy-Item "$gameDir\GTA5.exe" "$gameDir\RDR2.exe"
Copy-Item -Force "$gameDir\GTA5.exe" "$work\Portable\Brotato\Brotato.exe"

Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out RECT rect);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT point);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr window, int index);
}
'@
[Win]::SetProcessDPIAware() | Out-Null

function Get-WindowPid([IntPtr] $window) {
    $id = [uint32]0
    [Win]::GetWindowThreadProcessId($window, [ref] $id) | Out-Null
    $id
}

function Save-Screenshot([string] $name) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $image.Save((Join-Path $shots.FullName "$name.png"))
    $graphics.Dispose(); $image.Dispose()
}

function Wait-Until([string] $what, [scriptblock] $condition) {
    foreach ($attempt in 1..60) {
        if (& $condition) { Write-Host "ok: $what"; return }
        Start-Sleep -Milliseconds 500
    }
    Save-Screenshot 'failure'
    throw "Timed out waiting for: $what"
}

# The launcher's window, or the cheat menu while $script:root names it.
$script:root = [IntPtr]::Zero
function Get-Elements {
    $app.Refresh()
    $handle = if ($script:root -ne [IntPtr]::Zero) { $script:root } else { $app.MainWindowHandle }
    if ($handle -eq [IntPtr]::Zero) { return @() }
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
    $window.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
}

# Reads the cards the way a screen reader does: each card's status comes just
# before its title. (WebView2 ignores remote-debugging overrides when elevated,
# as CI runners are, so UI Automation is the way in.)
function Get-Cards {
    $statuses = @{ 'Not installed' = 'not_installed'; 'Ready' = 'ready'; 'Running' = 'running' }
    $cards = @{}
    $status = $null
    foreach ($element in Get-Elements) {
        $name = "$($element.Current.Name)".Trim()
        if ($statuses.ContainsKey($name) -and $element.Current.ControlType -eq [System.Windows.Automation.ControlType]::Text) {
            $status = $statuses[$name]
        }
        elseif ($name -eq 'GTA V') { $cards['gta-v'] = $status }
        elseif ($name -eq 'Red Dead Redemption 2') { $cards['rdr2'] = $status }
        elseif ($name -eq 'Minecraft Java') { $cards['minecraft-java'] = $status }
        elseif ($name -eq 'Brotato') { $cards['brotato'] = $status }
        elseif ($name -eq 'Counter-Strike 2') { $cards['cs2'] = $status }
    }
    $cards
}

# The texts of the "This PC" panel, in order: each tile's name, value and detail.
function Get-SystemPanel {
    $names = @(Get-Elements | ForEach-Object { "$($_.Current.Name)".Trim() } | Where-Object { $_ })
    $start = [array]::IndexOf($names, 'This PC')
    if ($start -lt 0) { return @() }
    $names[$start..($names.Count - 1)]
}

function Get-Tile([string[]] $panel, [string] $name) {
    $at = [array]::IndexOf($panel, $name)
    if ($at -ge 0) { $panel[$at + 1] }
}

function Invoke-Button([string] $name) {
    Wait-Until "button '$name'" {
        $button = Get-Elements | Where-Object {
            "$($_.Current.Name)".Trim() -eq $name -and
            $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button
        } | Select-Object -First 1
        if (-not $button) { return $false }
        # Buttons with a pressed state (the tabs) are toggles to UI Automation.
        $pattern = $null
        if ($button.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref] $pattern)) {
            $pattern.Invoke()
        }
        else { $button.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
        $true
    }
}

function Invoke-Switch([string] $name) {
    Wait-Until "switch '$name'" {
        $switch = Get-Elements | Where-Object {
            "$($_.Current.Name)".Trim() -eq $name -and
            $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::CheckBox
        } | Select-Object -First 1
        if (-not $switch) { return $false }
        $switch.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        $true
    }
}

function Send-OverlayHotkey {
    # Ctrl + Shift + O
    foreach ($key in 0x11, 0x10, 0x4F) { [Win]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
    foreach ($key in 0x4F, 0x10, 0x11) { [Win]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
}

$saved = @{ APPDATA = $env:APPDATA; PF86 = ${env:ProgramFiles(x86)}; ProgramData = $env:ProgramData }
$app = $null
$game = $null
try {
    # Point detection at the fake library. Only the child process sees these.
    $env:APPDATA = "$work\appdata"
    ${env:ProgramFiles(x86)} = "$work\pf86"
    $env:ProgramData = "$work\programdata"
    $app = Start-Process (Resolve-Path $Portable) -PassThru
    $env:APPDATA = $saved.APPDATA
    ${env:ProgramFiles(x86)} = $saved.PF86
    $env:ProgramData = $saved.ProgramData

    Wait-Until 'all five fake installs are ready' {
        $cards = Get-Cards
        $cards.'gta-v' -eq 'ready' -and $cards.'rdr2' -eq 'ready' -and $cards.'minecraft-java' -eq 'ready' -and $cards.'brotato' -eq 'ready' -and $cards.'cs2' -eq 'ready'
    }
    Start-Sleep 2
    Save-Screenshot 'launcher'

    $overlay = [Win]::FindWindow('TabeshOverlay', [NullString]::Value)
    if ($overlay -eq [IntPtr]::Zero) { throw 'The overlay window was not created.' }
    if ([Win]::IsWindowVisible($overlay)) { throw 'The overlay is visible without a game.' }

    $game = Start-Process "$gameDir\GTA5.exe" -PassThru
    Wait-Until 'the overlay is shown' { [Win]::IsWindowVisible($overlay) }
    Start-Sleep 1
    Save-Screenshot 'overlay'

    if ((Get-WindowPid ([Win]::GetForegroundWindow())) -ne $game.Id) { throw 'The game lost focus.' }
    $rect = New-Object Win+RECT
    [Win]::GetWindowRect($overlay, [ref] $rect) | Out-Null
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    Write-Host "overlay at $($rect.Left),$($rect.Top) - $($rect.Right),$($rect.Bottom) on $($screen.Width)x$($screen.Height)"
    if ($rect.Right -gt $screen.Width -or $rect.Right -lt $screen.Width - 80 -or $rect.Top -gt 80) {
        throw 'The overlay is not in the top-right corner of the game.'
    }
    $centre = New-Object Win+POINT
    $centre.X = ($rect.Left + $rect.Right) / 2
    $centre.Y = ($rect.Top + $rect.Bottom) / 2
    if ((Get-WindowPid ([Win]::WindowFromPoint($centre))) -ne $game.Id) { throw 'The overlay is not click-through.' }

    Send-OverlayHotkey
    Wait-Until 'the hotkey hides the overlay' { -not [Win]::IsWindowVisible($overlay) }
    Send-OverlayHotkey
    Wait-Until 'the hotkey shows it again' { [Win]::IsWindowVisible($overlay) }

    # Tabesh is hidden behind the game, and a hidden WebView does not refresh its
    # accessibility tree. Minimising the game reveals it; the overlay must go too.
    $game.Refresh()
    [Win]::ShowWindow($game.MainWindowHandle, 6) | Out-Null # SW_MINIMIZE
    Wait-Until 'the overlay hides while the game is minimised' { -not [Win]::IsWindowVisible($overlay) }
    Wait-Until 'GTA V is reported as running' { (Get-Cards).'gta-v' -eq 'running' }
    try {
        Wait-Until 'the system panel reads the processor, memory and frame rate' {
            $panel = @(Get-SystemPanel)
            (Get-Tile $panel 'Processor') -match '^\d+%$' -and
            (Get-Tile $panel 'Memory') -match '^[\d.]+ GB$' -and
            (Get-Tile $panel 'Frame rate (FPS)') -match '^\d+$' -and
            [int](Get-Tile $panel 'Frame rate (FPS)') -ge 20
        }
    }
    finally {
        # An annotation, so the readings can be checked without the full log.
        Write-Host "::notice::$((Get-SystemPanel) -join ' | ')"
    }
    Save-Screenshot 'running'

    # Long enough for the play time check below to be well clear of its minimum.
    Start-Sleep 5

    Stop-Process $game
    Wait-Until 'GTA V is ready again' { (Get-Cards).'gta-v' -eq 'ready' }

    try {
        Wait-Until 'the play time of GTA V is saved' {
            $played = (Get-Content "$config\playtime.json" -Raw | ConvertFrom-Json).'gta-v'
            $played.seconds -ge 3 -and $played.sessions -eq 1
        }
    }
    finally {
        # An annotation, so a wrong count can be read without the full log.
        Write-Host "::notice::playtime.json: $((Get-ChildItem $config -Filter 'playtime*' | ForEach-Object { "$($_.Name) $(Get-Content $_.FullName -Raw)" }) -replace '\s+', ' ')"
    }
    Invoke-Button 'Play time'
    Wait-Until 'the play time page is shown' {
        Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'Last 14 days' }
    }
    Save-Screenshot 'playtime'
    Invoke-Button 'Library'

    # "Full screen with overlay": the settings file is switched, and a game left
    # in a window is stretched over the screen.
    Invoke-Button 'Open Red Dead Redemption 2'
    Invoke-Button 'Overlay'
    # Its overlay is on, so Tabesh took it out of exclusive full screen itself.
    Wait-Until 'RDR2 is set to borderless' { (Get-Content $rdr2Settings -Raw) -match 'windowed value="2"' }
    $game = Start-Process "$gameDir\RDR2.exe" -PassThru
    Wait-Until 'the windowed game fills the screen without a frame' {
        $game.Refresh()
        if ($game.MainWindowHandle -eq [IntPtr]::Zero) { return $false }
        $area = New-Object Win+RECT
        [Win]::GetWindowRect($game.MainWindowHandle, [ref] $area) | Out-Null
        $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        # -16 is GWL_STYLE, 0xC00000 WS_CAPTION.
        ([Win]::GetWindowLong($game.MainWindowHandle, -16) -band 0xC00000) -eq 0 -and
        $area.Left -eq 0 -and $area.Top -eq 0 -and
        $area.Right -eq $screen.Width -and $area.Bottom -eq $screen.Height
    }
    Wait-Until 'the overlay is shown over it' { [Win]::IsWindowVisible($overlay) }
    Start-Sleep 2
    Save-Screenshot 'fill-screen'
    Stop-Process $game
    Wait-Until 'the overlay is gone' { -not [Win]::IsWindowVisible($overlay) }
    # The switch refuses until Tabesh has noticed that the game closed.
    Start-Sleep 4
    Invoke-Switch 'Full screen with overlay'
    Wait-Until 'the original RDR2 setting is back' { (Get-Content $rdr2Settings -Raw) -match 'windowed value="0"' }
    Invoke-Button 'Library'

    # Brotato draws with OpenGL, and a driver may give such a window that exactly
    # covers the screen exclusive fullscreen. Tabesh makes it one row taller.
    $game = Start-Process "$work\Portable\Brotato\Brotato.exe" -PassThru
    Wait-Until "Brotato's full screen reaches one row past the screen" {
        $game.Refresh()
        if ($game.MainWindowHandle -eq [IntPtr]::Zero) { return $false }
        $area = New-Object Win+RECT
        [Win]::GetWindowRect($game.MainWindowHandle, [ref] $area) | Out-Null
        $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $area.Top -eq 0 -and $area.Right -eq $screen.Width -and $area.Bottom -eq $screen.Height + 1
    }
    Wait-Until 'the overlay is shown over Brotato' { [Win]::IsWindowVisible($overlay) }
    Start-Sleep 2
    Save-Screenshot 'brotato'
    Stop-Process $game
    Wait-Until 'the overlay is gone again' { -not [Win]::IsWindowVisible($overlay) }

    # Cheats: the master switch adds Tabesh's script to the game's folder, the
    # other switches change its state file, and switching off removes it all.
    $brotato = "$work\Portable\Brotato"
    Invoke-Button 'Library'
    Invoke-Button 'Open Brotato'
    Invoke-Button 'Cheats'
    Invoke-Switch 'Cheats for this game'
    Wait-Until 'the cheat script is added to Brotato' {
        (Test-Path "$brotato\override.cfg") -and (Test-Path "$brotato\TabeshCheats\cheats.gd")
    }
    Wait-Until 'the save was backed up first' {
        Get-ChildItem "$config\backups\brotato-*\user\save.json" -ErrorAction SilentlyContinue
    }
    Invoke-Switch 'God mode'
    Wait-Until 'god mode is in the state file' {
        (Get-Content "$brotato\TabeshCheats\state.json" -Raw | ConvertFrom-Json).god
    }
    Start-Sleep 1
    Save-Screenshot 'cheats'
    Invoke-Switch 'Cheats for this game'
    Wait-Until 'the cheats are removed completely' {
        -not (Test-Path "$brotato\override.cfg") -and -not (Test-Path "$brotato\TabeshCheats")
    }
    Invoke-Button 'Library'

    # Muck: the master switch adds BepInEx and the plugin, and removes them.
    $muck = "$steam\steamapps\common\Muck"
    Invoke-Button 'Open Muck'
    Invoke-Button 'Cheats'
    Invoke-Switch 'Cheats for this game'
    Wait-Until 'BepInEx and the plugin are added to Muck' {
        (Test-Path "$muck\winhttp.dll") -and (Test-Path "$muck\BepInEx\core\BepInEx.dll") -and
        (Test-Path "$muck\BepInEx\plugins\TabeshCheats\TabeshCheats.dll")
    }
    Wait-Until 'Muck is set to borderless' {
        $now = Get-ItemProperty $muckKey
        $now.'Screenmanager Fullscreen mode_h3630240806' -eq 1 -and
        [Text.Encoding]::UTF8.GetString($now.save_h2088338340).Contains('<fullscreenMode>1<')
    }
    Invoke-Switch 'God mode'
    Wait-Until 'god mode is in the state file of the plugin' {
        (Get-Content "$muck\BepInEx\plugins\TabeshCheats\state.json" -Raw | ConvertFrom-Json).god
    }
    Start-Sleep 1
    Save-Screenshot 'cheats-muck'
    Invoke-Switch 'Cheats for this game'
    Wait-Until 'Muck is left as it was' {
        -not (Test-Path "$muck\winhttp.dll") -and -not (Test-Path "$muck\BepInEx")
    }
    Invoke-Button 'Library'

    # GTA V: Alt+W opens the cheat menu over the game, and a button there types
    # the game's own code into it.
    Invoke-Button 'Open GTA V'
    Invoke-Button 'Cheats'
    Invoke-Switch 'Cheats for this game'
    Start-Sleep 1
    Remove-Item "$gameDir\GTA5.exe.typed" -ErrorAction SilentlyContinue
    $game = Start-Process "$gameDir\GTA5.exe" -PassThru
    Wait-Until 'the game has the focus' { (Get-WindowPid ([Win]::GetForegroundWindow())) -eq $game.Id }
    # Long enough for Tabesh to notice the game and take Alt+W.
    Start-Sleep 4
    foreach ($key in 0x12, 0x57) { [Win]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
    foreach ($key in 0x57, 0x12) { [Win]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
    $menu = [Win]::FindWindow([NullString]::Value, 'Tabesh Cheats')
    Wait-Until 'Alt+W opens the cheat menu' { [Win]::IsWindowVisible($menu) }
    Start-Sleep 2
    Save-Screenshot 'cheat-menu'
    # Only as big as its panel, so the game stays in sight around it.
    $area = New-Object Win+RECT
    [Win]::GetWindowRect($menu, [ref] $area) | Out-Null
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    if ($area.Right - $area.Left -ge $screen.Width -or $area.Bottom - $area.Top -ge $screen.Height) {
        throw 'The cheat menu covers the whole screen.'
    }
    $script:root = $menu
    Invoke-Button 'Invincibility (5 min)'
    $script:root = [IntPtr]::Zero
    try {
        Wait-Until 'the code is typed into the game' {
            (Test-Path "$gameDir\GTA5.exe.typed") -and
            (Get-Content "$gameDir\GTA5.exe.typed" -Raw).Contains("``painkiller`r")
        }
    }
    finally {
        Write-Host "::notice::typed into the game: $((Get-Content "$gameDir\GTA5.exe.typed" -Raw -ErrorAction SilentlyContinue) -replace '\s', ' ')"
    }
    if ([Win]::IsWindowVisible($menu)) { throw 'The menu stayed over the game.' }
    Stop-Process $game
    Start-Sleep 4
    Invoke-Button 'Library'

    # "Overlay in true full screen": one button installs RivaTuner, and a game
    # that takes the whole screen then gets the overlay drawn inside it.
    # The page does not redraw while a game covers it; give it time to catch up
    # before pressing anything, and press again if a press went nowhere.
    Start-Sleep 3
    $rtssButton = 'Set up (installs RivaTuner)'
    foreach ($attempt in 1..3) {
        Invoke-Button 'Library'
        Start-Sleep 1
        Invoke-Button 'Open GTA V'
        Start-Sleep 1
        Invoke-Button 'Overlay'
        Start-Sleep 2
        if (Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq $rtssButton }) { break }
        Write-Host "::warning::no '$rtssButton' button on try $attempt; the page shows: $((Get-Elements | ForEach-Object { "$($_.Current.Name)".Trim() } | Where-Object { $_ }) -join ' | ')"
    }
    Invoke-Button $rtssButton
    foreach ($attempt in 1..180) {
        if (Get-Process RTSS -ErrorAction SilentlyContinue) { break }
        Start-Sleep 1
    }
    if (-not (Get-Process RTSS -ErrorAction SilentlyContinue)) { Save-Screenshot 'failure'; throw 'RivaTuner was not installed and started.' }
    Write-Host 'ok: RivaTuner is installed and running'
    Start-Sleep 5
    $script:osd = ''
    $inRivaTuner = {
        # RivaTuner creates it some time after its process starts.
        try { $map = [System.IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting('RTSSSharedMemoryV2') }
        catch { return $false }
        $view = $map.CreateViewAccessor()
        foreach ($slot in 1..($view.ReadUInt32(28) - 1)) {
            $at = $view.ReadUInt32(24) + $slot * $view.ReadUInt32(20)
            $bytes = New-Object byte[] 1024
            $view.ReadArray($at + 256, $bytes, 0, 256) | Out-Null
            if ([Text.Encoding]::ASCII.GetString($bytes, 0, 7) -ne "Tabesh`0") { continue }
            $view.ReadArray($at + 512, $bytes, 0, 1024) | Out-Null
            $script:osd = [Text.Encoding]::ASCII.GetString($bytes).Split([char]0)[0]
        }
        $view.Dispose(); $map.Dispose()
        $script:osd -match '<C=[0-9a-f]{6}>FPS' -and -not [Win]::IsWindowVisible($overlay)
    }
    try {
        # RivaTuner now and then misses a game that has only just started;
        # starting the game again is what a player would do.
        foreach ($attempt in 1..3) {
            $game = Start-Process "$gameDir\GTA5.exe" -PassThru
            foreach ($poll in 1..60) {
                if (& $inRivaTuner) { break }
                Start-Sleep -Milliseconds 500
            }
            if ((& $inRivaTuner) -or $attempt -eq 3) { break }
            Write-Host "::warning::RivaTuner did not take up the game on try $attempt"
            Stop-Process $game -ErrorAction SilentlyContinue
            Start-Sleep 4
        }
        Wait-Until 'the overlay text is in RivaTuner' $inRivaTuner
    }
    finally {
        Write-Host "::notice::RivaTuner text: $($script:osd -replace '\s+', ' ')"
    }
    Stop-Process $game
    Get-Process RTSS, RTSSHooksLoader*, EncoderServer* -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 4
    Invoke-Button 'Library'

    # The custom title bar drives the real window.
    $app.Refresh()
    $main = $app.MainWindowHandle
    Invoke-Button 'Maximize'
    Wait-Until 'the window is maximised' { [Win]::IsZoomed($main) }
    Start-Sleep 1
    Save-Screenshot 'maximised'
    # A game's card opens its own page, with Play and everything about the game.
    Invoke-Button 'Open GTA V'
    Wait-Until 'the game page has a Play button' {
        Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -like '*Play' }
    }
    Save-Screenshot 'game'
    Invoke-Button 'Overlay'
    Start-Sleep 1
    Save-Screenshot 'game-overlay'
    Invoke-Button 'Cheats'
    Wait-Until 'the cheats tab offers the in-game menu' {
        Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'Open the menu' }
    }
    Invoke-Button 'Customize'
    Invoke-Button 'Small'
    Wait-Until 'the page choice is saved' {
        (Get-Content "$config\settings.json" -Raw | ConvertFrom-Json).pages.'gta-v'.banner -eq 'small'
    }
    Save-Screenshot 'game-customize'
    Invoke-Button 'Settings'
    Invoke-Button 'Appearance'
    Invoke-Button 'Forest'
    Wait-Until 'the theme is saved' {
        (Get-Content "$config\settings.json" -Raw | ConvertFrom-Json).preferences.theme -eq 'forest'
    }
    Start-Sleep 1
    Save-Screenshot 'settings'
    # Starting with Windows is a real registry entry; on and off again.
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    Invoke-Button 'General'
    Invoke-Switch 'Start with Windows'
    Wait-Until 'Tabesh is set to start with Windows' {
        (Get-ItemProperty $run -ErrorAction SilentlyContinue).Tabesh -like '*--autostart'
    }
    Start-Sleep 1
    Save-Screenshot 'settings-general'
    Invoke-Switch 'Start with Windows'
    Wait-Until 'Tabesh no longer starts with Windows' {
        -not (Get-ItemProperty $run -ErrorAction SilentlyContinue).Tabesh
    }

    # The Controllers page. The runner has no controller; listing the PC's
    # devices must still come to an end.
    Invoke-Button 'Controllers'
    Wait-Until 'the controllers are looked for' {
        Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'No controller connected' }
    }
    Save-Screenshot 'controllers'

    # The Control page, against a stand-in for OpenRGB's server.
    $rgbLog = "$work\openrgb.log"
    $fake = Start-Process python -PassThru -NoNewWindow -ArgumentList "`"$PSScriptRoot\fake-openrgb.py`"", "`"$rgbLog`""
    try {
        # The page asks as it opens, so the server must be listening by then.
        Wait-Until 'the stand-in for OpenRGB listens' {
            Get-NetTCPConnection -LocalPort 6742 -State Listen -ErrorAction SilentlyContinue
        }
        Invoke-Button 'Control'
        Wait-Until 'the lights are listed' {
            Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'Test Motherboard' }
        }
        Start-Sleep 1
        Save-Screenshot 'control'
        Invoke-Button 'Turn all off'
        Wait-Until 'both devices are switched off' {
            $sent = Get-Content $rgbLog -ErrorAction SilentlyContinue
            ($sent -match '^1101 0 ') -and ($sent -match '^1101 1 ')
        }
        # The case fans, through the board's steady effect.
        Invoke-Button 'Case fans'
        Invoke-Button '#00ff44'
        Wait-Until 'the fans are coloured' {
            (Get-Content $rgbLog -ErrorAction SilentlyContinue) -match '^1101 0 .*00ff4400$'
        }
        Start-Sleep 1
        Save-Screenshot 'control-fans'
        Clear-Content $rgbLog
        Invoke-Button 'Turn the lights back on'
        Wait-Until 'the board gets an effect again' {
            (Get-Content $rgbLog -ErrorAction SilentlyContinue) -match '^1101 0 '
        }
    }
    finally {
        Stop-Process $fake -Force -ErrorAction SilentlyContinue
    }
    Invoke-Button 'Restore'
    Wait-Until 'the window is restored' { -not [Win]::IsZoomed($main) }
    Invoke-Button 'Minimize'
    Wait-Until 'the window is minimised' { [Win]::IsIconic($main) }
    [Win]::ShowWindow($main, 9) | Out-Null # SW_RESTORE
    Start-Sleep 1
    Invoke-Button 'Close'
    Wait-Until 'Tabesh exits' { $app.HasExited }
}
finally {
    if ($game -and -not $game.HasExited) { Stop-Process $game -Force }
    if ($app -and -not $app.HasExited) { Stop-Process $app -Force }
}

# The frame timing helper, standing in for the launcher that would create the
# shared memory and ask about a game. A launcher closed a moment ago may still
# be letting go of its own.
$map = [System.IO.MemoryMappedFiles.MemoryMappedFile]::CreateOrOpen('Local\TabeshFrames', 516)
$view = $map.CreateViewAccessor()
$game = Start-Process "$gameDir\GTA5.exe" -PassThru
$helper = Start-Process (Resolve-Path $Portable) -PassThru -ArgumentList '--frames', $PID, "`"$env:USERDOMAIN\$env:USERNAME`""
try {
    $view.Write(4, [uint32] $game.Id)
    Wait-Until 'the helper reports the frame rate' {
        $view.ReadUInt32(132) -eq $game.Id -and $view.ReadSingle(136) -ge 20
    }
    Write-Host "::notice::frame timing helper: $($view.ReadSingle(136)) FPS, 1% low $($view.ReadSingle(140))"
}
finally {
    Stop-Process $game, $helper -Force -ErrorAction SilentlyContinue
    $view.Dispose(); $map.Dispose()
}

# Self-update against the real releases. A new version can only be installed
# while this build is older than the latest release (as in CI); a release build
# is newer, and must say it is up to date.
$headers = @{}
if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
$release = Invoke-RestMethod https://api.github.com/repos/Manixpcshot/tabesh/releases/latest -Headers $headers
$latest = [version] $release.tag_name.TrimStart('v')
$built = [version] (Get-Item $Portable).VersionInfo.ProductVersion
$canUpdate = $latest -gt $built
Write-Host "this build is $built, the latest release is $latest"
New-File "$config\settings.json" '{ "preferences": { "check_updates": true } }'

function Get-Running([string] $path) {
    Get-Process | Where-Object { $_.Path -eq $path }
}

function Stop-Running([string] $path) {
    Get-Running $path | Stop-Process -Force
    Wait-Until "$path is closed" { -not (Get-Running $path) }
}

# A system proxy the way some VPN apps write it, with a trailing slash, which
# WinHTTP rejects with error 87. Nothing listens there, so Tabesh has to find
# its own way round both problems.
$internet = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
Set-ItemProperty $internet ProxyServer 'http://127.0.0.1:1/'
Set-ItemProperty $internet ProxyEnable 1 -Type DWord

$copy = "$work\update\Tabesh.exe"
New-Item -ItemType Directory -Force (Split-Path $copy) | Out-Null
Copy-Item $Portable $copy
try {
    $app = Start-Process $copy -PassThru
    if ($canUpdate) {
        Wait-Until 'the update is offered' {
            Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'Update now' }
        }
        Save-Screenshot 'update'
        Invoke-Button 'Update now'
        Wait-Until 'the old copy exits' { $app.HasExited }
        $asset = $release.assets | Where-Object name -eq 'Tabesh-portable.exe'
        $hash = (Get-FileHash $copy).Hash
        if ("sha256:$hash" -ne $asset.digest) { throw "The portable copy was not replaced: $hash" }
        Wait-Until 'the new portable copy is running' { Get-Running $copy }
    }
    else {
        Invoke-Button 'Settings'
        Invoke-Button 'About'
        Invoke-Button 'Check for updates'
        Wait-Until 'it is up to date' {
            Get-Elements | Where-Object { "$($_.Current.Name)".Trim() -eq 'You have the latest version.' }
        }
    }
}
finally {
    Stop-Running $copy
}

# The installer installs silently for the current user.
Start-Process (Resolve-Path $Setup) -ArgumentList '/S' -Wait
$installed = Join-Path $env:LOCALAPPDATA 'Tabesh\tabesh.exe'
if (-not (Test-Path $installed)) { throw "The installer did not create $installed" }
Write-Host "ok: installed to $installed"

if ($canUpdate) {
    try {
        $app = Start-Process $installed -PassThru
        Invoke-Button 'Update now'
        Wait-Until 'the installed copy exits' { $app.HasExited }
        Wait-Until "version $latest is installed" {
            (Test-Path $installed) -and
            [version] (Get-Item $installed).VersionInfo.ProductVersion -eq $latest
        }
        Wait-Until 'the installer restarts Tabesh' { Get-Running $installed }
    }
    finally {
        Stop-Running $installed
    }
}
Set-ItemProperty $internet ProxyEnable 0 -Type DWord
# Shown on the run's summary page, so a skipped update is not mistaken for a tested one.
if ($canUpdate) { Write-Host "::notice::Self-update tested: portable and installed copies went from $built to $latest." }
else { Write-Host "::notice::Self-update not exercised: this build ($built) is not older than $latest." }
