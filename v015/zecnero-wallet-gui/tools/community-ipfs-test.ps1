#Requires -Version 7.0
<#
.SYNOPSIS
Run three isolated Kubo peers and the GUI's ignored media tests on Windows.
.EXAMPLE
pwsh -File tools/community-ipfs-test.ps1 -KuboExe C:\Kubo\ipfs.exe -TestExe C:\build\deps\zecnero_wallet_gui-....exe -TempRoot C:\work
.DESCRIPTION
Use Kubo 0.43.2 and the desktop Rust test binary built with cargo test --no-run.
The temporary root must be an existing local directory. No installed daemon,
public bootstrap node or pre-existing IPFS repository is needed.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$KuboExe,
    [Parameter(Mandatory)][string]$TestExe,
    [Parameter(Mandatory)][string]$TempRoot
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This test harness requires Windows PowerShell 7.' }
$KuboExe = (Get-Item -LiteralPath $KuboExe -ErrorAction Stop).FullName
$TestExe = (Get-Item -LiteralPath $TestExe -ErrorAction Stop).FullName
$parent = Get-Item -LiteralPath $TempRoot -Force
foreach ($path in @($KuboExe, $TestExe, $parent.FullName)) {
    if ($path -notmatch '^[a-zA-Z]:\\' -or
        [IO.DriveInfo]::new([IO.Path]::GetPathRoot($path)).DriveType -ne 'Fixed') {
        throw 'Choose local executables and a local test directory.'
    }
}
if (-not $parent.PSIsContainer -or ($parent.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'The test parent directory must exist and cannot be a link.'
}
$label = 'zecmail-ipfs-' + [guid]::NewGuid().ToString('N')
$run = Join-Path $parent.FullName $label
$descriptor = Join-Path $run 'transfer.json'
$ports = [Collections.Generic.HashSet[int]]::new()
$nodes = @()
$httpHandler = [Net.Http.HttpClientHandler]::new()
$httpHandler.UseProxy = $false
$httpHandler.AllowAutoRedirect = $false
$http = [Net.Http.HttpClient]::new($httpHandler)
$http.Timeout = [TimeSpan]::FromSeconds(10)

function New-LoopbackPort {
    do {
        $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
        try {
            $listener.ExclusiveAddressUse = $true
            $listener.Start()
            $port = $listener.LocalEndpoint.Port
        } finally { $listener.Stop() }
    } until ($ports.Add($port))
    return $port
}

# Nothing is set on the parent process. In particular no user IPFS_PATH, API,
# proxy configuration, Rust test options, or logging destinations are inherited.
function Start-IsolatedCommand($Node, [string]$Exe, [string[]]$Arguments) {
    $info = [Diagnostics.ProcessStartInfo]::new($Exe)
    $info.WorkingDirectory = $Node.Dir
    $info.CreateNoWindow = $true
    $info.WindowStyle = 'Hidden'
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.Environment.Clear()
    foreach ($name in 'SystemRoot','WINDIR','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE') {
        $info.Environment[$name] = [Environment]::GetEnvironmentVariable($name)
    }
    $info.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    foreach ($name in 'HOME','USERPROFILE','APPDATA','LOCALAPPDATA','TEMP','TMP') {
        $info.Environment[$name] = $Node.Dir
    }
    $info.Environment['IPFS_PATH'] = $Node.Repo
    $info.Environment['LIBP2P_FORCE_PNET'] = '1'
    $info.Environment['ZECMAIL_TEST_KUBO_RPC'] = $Node.Api
    $info.Environment['ZECMAIL_TEST_GATEWAY'] = $Node.Gateway
    $info.Environment['ZECMAIL_TEST_TRANSFER'] = $descriptor
    foreach ($arg in $Arguments) { $info.ArgumentList.Add($arg) }
    $proc = [Diagnostics.Process]::Start($info)
    return @{
        Process = $proc
        Output = $proc.StandardOutput.ReadToEndAsync()
        Errors = $proc.StandardError.ReadToEndAsync()
    }
}

function Invoke-IsolatedCommand($Node, [string]$Exe, [string[]]$Arguments) {
    $job = Start-IsolatedCommand $Node $Exe $Arguments
    try {
        if (-not $job.Process.WaitForExit(90000)) { throw "Timed out in $($Arguments[0])" }
        if ($job.Process.ExitCode -ne 0) {
            throw "Node $($Node.Name) failed $($Arguments[0])`n$($job.Errors.Result)`n$($job.Output.Result)"
        }
        return $job.Output.Result
    } finally {
        if (-not $job.Process.HasExited) {
            $job.Process.Kill()
            $job.Process.WaitForExit()
        }
        $job.Process.Dispose()
    }
}

function New-TestPeer([string]$Name) {
    $dir = (New-Item -ItemType Directory -Path (Join-Path $run $Name)).FullName
    $rpcPort = New-LoopbackPort
    $gatewayPort = New-LoopbackPort
    $swarmPort = New-LoopbackPort
    $node = @{
        Name = $Name
        Dir = $dir
        Repo = Join-Path $dir 'repo'
        Api = "http://127.0.0.1:$rpcPort"
        Gateway = "http://127.0.0.1:$gatewayPort"
        Swarm = "/ip4/127.0.0.1/tcp/$swarmPort"
        Daemon = $null
    }
    $null = Invoke-IsolatedCommand $node $KuboExe @('init','--offline','--profile=test','--empty-repo')
    $file = Join-Path $node.Repo 'config'
    $cfg = [IO.File]::ReadAllText($file) | ConvertFrom-Json -AsHashtable
    $node.Id = $cfg.Identity.PeerID
    if ($node.Id -cnotmatch '^[a-zA-Z0-9]{32,64}$') { throw 'Invalid test peer ID.' }
    $cfg.Addresses.API = "/ip4/127.0.0.1/tcp/$rpcPort"
    $cfg.Addresses.Gateway = "/ip4/127.0.0.1/tcp/$gatewayPort"
    $cfg.Addresses.Swarm = @($node.Swarm)
    $cfg.Bootstrap = @()
    $cfg.AutoConf = @{ Enabled = $false }
    $cfg.AutoTLS = @{ Enabled = $false }
    $cfg.Discovery.MDNS.Enabled = $false
    $cfg.Peering.Peers = @()
    $cfg.Routing = @{ Type = 'none'; DelegatedRouters = @() }
    $cfg.Ipns.DelegatedPublishers = @()
    $cfg.Provide = @{ Enabled = $false }
    $cfg.Gateway.NoDNSLink = $true
    $cfg.Swarm.DisableNatPortMap = $true
    $cfg.Swarm.RelayClient = @{ Enabled = $false }
    $cfg.Swarm.RelayService = @{ Enabled = $false }
    $cfg.Swarm.Transports.Network = @{
        TCP = $true; QUIC = $false; Websocket = $false; WebTransport = $false; WebRTCDirect = $false
    }
    # Deny all IPv6 and the complement of IPv4 loopback. No public discovery.
    $cfg.Swarm.AddrFilters = @(
        '/ip6/::/ipcidr/0', '/ip4/0.0.0.0/ipcidr/2', '/ip4/64.0.0.0/ipcidr/3',
        '/ip4/96.0.0.0/ipcidr/4', '/ip4/112.0.0.0/ipcidr/5', '/ip4/120.0.0.0/ipcidr/6',
        '/ip4/124.0.0.0/ipcidr/7', '/ip4/126.0.0.0/ipcidr/8', '/ip4/128.0.0.0/ipcidr/1'
    )
    [IO.File]::WriteAllText($file, ($cfg | ConvertTo-Json -Depth 64))
    [IO.File]::WriteAllText((Join-Path $node.Repo 'swarm.key'), $privateSwarm)
    return $node
}

# Kubo's refs/local and repo/gc endpoints return streams of JSON objects.
function Invoke-PeerRpc($Node, [string]$Method) {
    if ($Node.Daemon.Process.HasExited) { throw "Node $($Node.Name) exited." }
    $response = $http.PostAsync("$($Node.Api)/api/v0/$Method", $null).GetAwaiter().GetResult()
    try {
        if (-not $response.IsSuccessStatusCode) { throw "Kubo RPC $Method failed on $($Node.Name)." }
        $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
        foreach ($line in ($body -split "`n")) {
            if (-not $line.Trim()) { continue }
            $row = $line | ConvertFrom-Json -AsHashtable
            if ($row.Err -or $row.Error) { throw "Kubo RPC $Method reported an error." }
            $row
        }
    } finally { $response.Dispose() }
}

function Start-TestPeer($Node) {
    $Node.Daemon = Start-IsolatedCommand $Node $KuboExe @('daemon','--routing=none')
    $until = [DateTime]::UtcNow.AddSeconds(30)
    do {
        if ($Node.Daemon.Process.HasExited) { throw "Node $($Node.Name) failed to start. $($Node.Daemon.Errors.Result)" }
        try { $who = Invoke-PeerRpc $Node 'id' } catch { $who = $null }
        if ($who) {
            if ($who.ID -cne $Node.Id) { throw 'Unexpected node on the assigned RPC port.' }
            foreach ($addr in $who.Addresses) {
                if ($addr -cne "$($Node.Swarm)/p2p/$($Node.Id)") { throw 'Unexpected swarm address.' }
            }
            return
        }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $until)
    throw "Node $($Node.Name) was not ready after 30 seconds."
}

function Stop-TestPeer($Node) {
    if (-not $Node.Daemon) { return }
    $proc = $Node.Daemon.Process
    try {
        if (-not $proc.HasExited) {
            try {
                if ((Invoke-PeerRpc $Node 'id').ID -ceq $Node.Id) {
                    $null = Invoke-PeerRpc $Node 'shutdown'
                }
            } catch { } # The daemon may close the socket before sending its response.
            if (-not $proc.WaitForExit(10000)) { $proc.Kill(); $proc.WaitForExit() }
        }
    } finally {
        $proc.Dispose()
        $Node.Daemon = $null
    }
}

function Assert-Swarm($Node, $Other) {
    $peers = (Invoke-PeerRpc $Node 'swarm/peers').Peers
    $expected = if ($Other) { 1 } else { 0 }
    if ($peers.Count -ne $expected) { throw "Unexpected peer count on $($Node.Name)." }
    foreach ($peer in $peers) {
        if ($peer.Peer -cne $Other.Id -or $peer.Addr -notmatch '^/ip4/127\.0\.0\.1/tcp/\d+$') {
            throw "Unexpected swarm connection on $($Node.Name)."
        }
    }
}

function Connect-TestPeers($From, $To) {
    $address = [Uri]::EscapeDataString("$($To.Swarm)/p2p/$($To.Id)")
    $null = Invoke-PeerRpc $From "swarm/connect?arg=$address"
    Assert-Swarm $From $To
    Assert-Swarm $To $From
}

function Assert-Blocks($Node, [switch]$Absent, [switch]$Pinned) {
    # refs/local reads only this repository. block/stat can fetch missing data.
    $actual = @(Invoke-PeerRpc $Node 'refs/local' | ForEach-Object { $_.Ref })
    foreach ($cid in $cids) {
        if ($Absent) {
            # Kubo can initialize its own MFS root even in an empty repository.
            if ($actual -ccontains $cid) { throw "Node $($Node.Name) already has $cid." }
            continue
        }
        if ($actual -cnotcontains $cid) { throw "Node $($Node.Name) lacks $cid." }
        if ($Pinned) {
            $pins = Invoke-PeerRpc $Node "pin/ls?arg=$cid&type=recursive"
            if ($pins.Keys[$cid].Type -ne 'recursive') { throw "Missing pin on $($Node.Name)." }
        }
    }
}

function Invoke-MediaTest($Node, [string]$Case) {
    $name = "commands::community::media::tests::kubo_$Case"
    $output = Invoke-IsolatedCommand $Node $TestExe @($name,'--exact','--ignored','--color','never')
    if ($output -notmatch 'test result: ok\. 1 passed; 0 failed;') {
        throw "Expected one successful $name test. Check the GUI test binary."
    }
}

$owned = $false
try {
    $null = New-Item -ItemType Directory -Path $run
    $owned = $true
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    & "$env:SystemRoot\System32\icacls.exe" $run /inheritance:r /grant:r "*$($user):(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    if ($LASTEXITCODE) { throw 'Failed to restrict test directory permissions.' }
    $key = [byte[]]::new(32)
    [Security.Cryptography.RandomNumberGenerator]::Fill($key)
    $hex = [BitConverter]::ToString($key).Replace('-','').ToLowerInvariant()
    $privateSwarm = "/key/swarm/psk/1.0.0/`n/base16/`n$hex`n"
    $a = New-TestPeer 'A'
    $b = New-TestPeer 'B'
    $nodes = @($a,$b)
    Start-TestPeer $a
    Start-TestPeer $b
    Assert-Swarm $a $null
    Assert-Swarm $b $null
    Invoke-MediaTest $a 'sender'
    $media = [IO.File]::ReadAllText($descriptor) | ConvertFrom-Json
    $cids = @($media.cid, $media.thumb)
    if ($cids[0] -eq $cids[1] -or ($cids -cnotmatch '^bafkrei[a-z2-7]{52}$')) {
        throw 'Expected two different raw SHA-256 CIDs.'
    }
    Assert-Blocks $a -Pinned
    Write-Host 'A uploaded and pinned two blocks.'
    Assert-Blocks $b -Absent
    Connect-TestPeers $b $a
    Invoke-MediaTest $b 'keeper'
    Assert-Blocks $b -Pinned
    Stop-TestPeer $a
    $null = Invoke-PeerRpc $b 'repo/gc?stream-errors=true'
    Stop-TestPeer $b
    Start-TestPeer $b
    Assert-Swarm $b $null
    Assert-Blocks $b -Pinned
    Write-Host 'B kept both pins through garbage collection and restart with A offline.'

    $c = New-TestPeer 'C'
    $nodes += $c
    Start-TestPeer $c
    Assert-Swarm $c $null
    Assert-Blocks $c -Absent
    Connect-TestPeers $c $b
    Invoke-MediaTest $c 'receiver'
    Assert-Swarm $c $b
    Assert-Blocks $c
    Write-Host 'C fetched and validated both blocks from B using an empty repository and cache.'
} finally {
    foreach ($node in $nodes) { Stop-TestPeer $node }
    $http.Dispose()
    if ($owned) {
        $item = Get-Item -LiteralPath $run -Force
        if ($item.Parent.FullName -ne $parent.FullName -or $item.Name -cne $label -or
            ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Unexpected test directory. Refusing cleanup.'
        }
        Remove-Item -LiteralPath $item.FullName -Recurse -Force
    }
}
