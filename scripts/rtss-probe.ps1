# Temporary: can RivaTuner be installed unattended, and does a line of ours show
# inside a game in exclusive fullscreen?
$notes = @()
function Note($t) { Write-Host $t; $script:notes += $t }
trap { Note "ERROR line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"; Write-Host "::notice::$($notes -join '%0A')"; break }
Note "winget: $((Get-Command winget -ErrorAction SilentlyContinue).Source)"
if (Get-Command winget -ErrorAction SilentlyContinue) {
    winget install --id Guru3D.RTSS -e --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
    Note "winget exit: $LASTEXITCODE"
}
$exe = 'C:\Program Files (x86)\RivaTuner Statistics Server\RTSS.exe'
if (-not (Test-Path $exe)) {
    Invoke-WebRequest 'https://ftp.nluug.nl/pub/games/PC/guru3d/afterburner/[Guru3D]-RTSSSetup737Build28314.zip' -OutFile rtss.zip
    Expand-Archive rtss.zip rtss
    Start-Process (Get-ChildItem rtss -Filter *.exe)[0].FullName '/S' -Wait
    Note 'installed from the zip'
}
Note "exe: $(Test-Path $exe)"
Get-ChildItem 'HKLM:\SOFTWARE\WOW6432Node\Unwinder' -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
    $k = $_; Note "$($k.Name): $(($k.Property | ForEach-Object { "$_=$($k.GetValue($_))" }) -join '; ')"
}
Start-Process $exe
Start-Sleep 8

Set-Content game.cs @'
using System; using System.Drawing; using System.Windows.Forms; using System.Runtime.InteropServices;
class Game : Form {
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [StructLayout(LayoutKind.Sequential)] struct SwapChain {
        public uint Width, Height, Numerator, Denominator, Format, Scanline, Scaling, Count, Quality, Usage, Buffers;
        public IntPtr Window; public int Windowed; public uint Effect, Flags;
    }
    [DllImport("d3d11.dll")] static extern int D3D11CreateDeviceAndSwapChain(IntPtr adapter, int driver,
        IntPtr software, uint flags, IntPtr levels, uint count, uint sdk, ref SwapChain description,
        out IntPtr chain, out IntPtr device, out int level, out IntPtr context);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int Present(IntPtr self, uint sync, uint flags);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetFullscreen(IntPtr self, int on, IntPtr output);
    static T Method<T>(IntPtr o, int i) { return (T)(object)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(Marshal.ReadIntPtr(o), i * IntPtr.Size), typeof(T)); }
    protected override void OnShown(EventArgs e) {
        base.OnShown(e);
        keybd_event(0x12, 0, 0, UIntPtr.Zero); keybd_event(0x12, 0, 2, UIntPtr.Zero);
        SetForegroundWindow(Handle);
        var d = new SwapChain { Format = 28, Count = 1, Usage = 0x20, Buffers = 1, Window = Handle, Windowed = 1 };
        IntPtr chain, device, context; int level;
        Marshal.ThrowExceptionForHR(D3D11CreateDeviceAndSwapChain(IntPtr.Zero, 5, IntPtr.Zero, 0, IntPtr.Zero,
            0, 7, ref d, out chain, out device, out level, out context));
        var hr = Method<SetFullscreen>(chain, 10)(chain, 1, IntPtr.Zero);
        System.IO.File.WriteAllText("fullscreen.txt", hr.ToString("X"));
        var present = Method<Present>(chain, 8);
        var timer = new Timer { Interval = 15 };
        timer.Tick += delegate { present(chain, 0, 0); };
        timer.Start();
    }
    [STAThread] static void Main() {
        Application.Run(new Game { FormBorderStyle = FormBorderStyle.None, Bounds = Screen.PrimaryScreen.Bounds,
            StartPosition = FormStartPosition.Manual, BackColor = Color.Black });
    }
}
'@
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /out:game.exe /r:System.Windows.Forms.dll /r:System.Drawing.dll game.cs
$game = Start-Process .\game.exe -PassThru -WorkingDirectory $PWD
Start-Sleep 8
Note "SetFullscreenState: $(Get-Content fullscreen.txt -ErrorAction SilentlyContinue)"
Add-Type 'using System.Runtime.InteropServices; public static class Q { [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int s); }'
$state = 0; [Q]::SHQueryUserNotificationState([ref] $state) | Out-Null
Note "notification state: $state (3 is D3D full screen)"

$map = [System.IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting('RTSSSharedMemoryV2')
$view = $map.CreateViewAccessor()
$v = { param($o) $view.ReadUInt32($o) }
Note "version $('{0:X}' -f (& $v 4)) app entry $(& $v 8) osd entry $(& $v 20)"
foreach ($i in 0..((& $v 16) - 1)) {
    $at = (& $v 12) + $i * (& $v 8)
    if ((& $v $at) -eq $game.Id) { Note "hooked: frames $(& $v ($at + 276)) in $((& $v ($at + 272)) - (& $v ($at + 268))) ms" }
}
$entry = (& $v 24) + (& $v 20)
$text = [Text.Encoding]::ASCII.GetBytes("<C=FF00FF><S=200>TABESH PROBE 123456789<S><C>`0")
$owner = [Text.Encoding]::ASCII.GetBytes("Tabesh`0")
$view.WriteArray($entry + 256, $owner, 0, $owner.Length)
$view.WriteArray($entry + 512, $text, 0, $text.Length)
$view.Write(32, [uint32]((& $v 32) + 1))
Start-Sleep 3
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($image).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$count = 0
foreach ($x in 0..($b.Width - 1)) { foreach ($y in 0..200) { $p = $image.GetPixel($x, $y); if ($p.R -gt 180 -and $p.B -gt 180 -and $p.G -lt 80) { $count++ } } }
Note "screen $($b.Width)x$($b.Height), magenta pixels inside the game: $count"
Stop-Process $game
Get-Process RTSS*, Encoder* -ErrorAction SilentlyContinue | Stop-Process -Force
Write-Host "::notice::$($notes -join '%0A')"
