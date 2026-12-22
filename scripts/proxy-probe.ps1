# Temporary: which proxy settings make WinHTTP answer with error 87?
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Probe {
    const string W = "winhttp.dll";
    [DllImport(W, CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr WinHttpOpen(string a, uint type, string proxy, string bypass, uint flags);
    [DllImport(W, CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr WinHttpConnect(IntPtr s, string host, ushort port, uint r);
    [DllImport(W, CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr WinHttpOpenRequest(IntPtr c, string verb, string path, string ver, string refr, IntPtr accept, uint flags);
    [DllImport(W, SetLastError=true)] static extern bool WinHttpSetTimeouts(IntPtr h, int a, int b, int c, int d);
    [DllImport(W, SetLastError=true)] static extern bool WinHttpSendRequest(IntPtr r, IntPtr h, uint hl, IntPtr o, uint ol, uint total, UIntPtr ctx);
    [DllImport(W, SetLastError=true)] static extern bool WinHttpReceiveResponse(IntPtr r, IntPtr reserved);
    [DllImport(W)] static extern bool WinHttpCloseHandle(IntPtr h);
    static string Fail(string step) { return step + " " + Marshal.GetLastWin32Error(); }
    public static string Get(uint type, string proxy) {
        IntPtr s = WinHttpOpen("probe", type, proxy, null, 0);
        if (s == IntPtr.Zero) return Fail("open");
        try {
            WinHttpSetTimeouts(s, 5000, 5000, 5000, 5000);
            IntPtr c = WinHttpConnect(s, "api.github.com", 443, 0);
            if (c == IntPtr.Zero) return Fail("connect");
            IntPtr r = WinHttpOpenRequest(c, "GET", "/zen", null, null, IntPtr.Zero, 0x00800000);
            if (r == IntPtr.Zero) return Fail("request");
            if (!WinHttpSendRequest(r, IntPtr.Zero, 0, IntPtr.Zero, 0, 0, UIntPtr.Zero)) return Fail("send");
            if (!WinHttpReceiveResponse(r, IntPtr.Zero)) return Fail("receive");
            return "ok";
        } finally { WinHttpCloseHandle(s); }
    }
}
'@
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$servers = @(
    '', '127.0.0.1:1', 'http://127.0.0.1:1', 'http://127.0.0.1:1/', '127.0.0.1:1/', 'https://127.0.0.1:1',
    'socks=127.0.0.1:1', 'socks5://127.0.0.1:1', 'socks=socks5://127.0.0.1:1',
    'http=127.0.0.1:1;https=127.0.0.1:1;socks=127.0.0.1:1', 'http=http://127.0.0.1:1;https=http://127.0.0.1:1',
    'http://[::1]:1', 'localhost:1', 'http://user:pass@127.0.0.1:1', '127.0.0.1', ':1', '127.0.0.1:', '127.0.0.1:0', ' 127.0.0.1:1 '
)
function Report([string] $label) {
    $auto = [Probe]::Get(4, $null)
    $default = [Probe]::Get(0, $null)
    $direct = [Probe]::Get(1, $null)
    Write-Host "$label => automatic=$auto default=$default direct=$direct"
    $script:lines += "$label => auto=$auto def=$default direct=$direct"
}
$lines = @()
foreach ($server in $servers) {
    if ($server) {
        Set-ItemProperty $key ProxyEnable 1 -Type DWord
        Set-ItemProperty $key ProxyServer $server
    }
    else { Set-ItemProperty $key ProxyEnable 0 -Type DWord }
    Report "[$server]"
    if ($server) { Write-Host "   named: $([Probe]::Get(3, $server))"; $lines += "   named=$([Probe]::Get(3, $server))" }
}
Set-ItemProperty $key ProxyEnable 0 -Type DWord
foreach ($pac in 'http://127.0.0.1:1/proxy.pac', 'file://C:/nothing.pac', 'http://[::1]:1/pac', 'garbage', 'http://127.0.0.1:1/pac?t=1 2') {
    Set-ItemProperty $key AutoConfigURL $pac
    Report "pac $pac"
}
Remove-ItemProperty $key AutoConfigURL
Write-Host "::notice::$($lines -join '%0A')"
