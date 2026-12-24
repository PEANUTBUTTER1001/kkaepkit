param(
    [Parameter(Mandatory)][string]$Directory,
    [int]$Skip = 0,
    [string]$NextRun
)
$ErrorActionPreference = 'Stop'
$pc = @(Import-Csv -LiteralPath (Join-Path $Directory 'pc.csv'))
$phone = @(Import-Csv -LiteralPath (Join-Path $Directory 'wifi.csv'))
if ($pc.Count -ne $phone.Count -or $Skip -lt 0 -or $Skip -ge $pc.Count) {
    throw "PC=$($pc.Count) phone=$($phone.Count) skip=$Skip"
}

$slope = 0.0
if ($NextRun) {
    function Read-ClockOffset([string]$Path) {
        $clock = Get-Content -Raw -LiteralPath (Join-Path $Path 'sync.txt')
        if ($clock -notmatch 'offset_us=(-?\d+)') { throw "Missing clock offset" }
        return [long]$Matches[1]
    }
    $next = Import-Csv -LiteralPath (Join-Path $NextRun 'pc.csv') | Select-Object -First 1
    if ([long]$next.start_us -le [long]$pc[-1].start_us) { throw 'Expected later calibration' }
    $slope = ((Read-ClockOffset $Directory) - (Read-ClockOffset $NextRun)) /
        ([long]$next.start_us - [long]$pc[0].start_us)
}

function Measure-ProbeLatency([string]$Stage, [array]$Values) {
    $sorted = @($Values | Where-Object { $_ -ne '' -and $null -ne $_ } |
        ForEach-Object { [long]$_ } | Sort-Object)
    if (!$sorted.Count) { throw "No samples for $Stage" }
    [pscustomobject]@{
        Stage = $Stage
        Samples = $sorted.Count
        Missing = $pc.Count - $Skip - $sorted.Count
        MinMs = $sorted[0] / 1000
        MedianMs = ($sorted[[math]::Floor(($sorted.Count-1)/2)] +
            $sorted[[math]::Floor($sorted.Count/2)]) / 2000
        P95Ms = $sorted[[math]::Ceiling($sorted.Count*0.95)-1] / 1000
        MaxMs = $sorted[-1] / 1000
    }
}

$rows = for ($i = $Skip; $i -lt $pc.Count; $i++) {
    $p = $pc[$i]
    $f = $phone[$i]
    if ($p.id -ne "$i" -or $f.id -ne "$i" -or [long]$f.pts_us -ne 33333L*$i) {
        throw "Unexpected frame at $i"
    }
    $adjust = [math]::Round($slope * ([long]$p.start_us - [long]$pc[0].start_us))
    [pscustomobject]@{
        Capture = $p.capture_us
        ConvertSubmit = $p.convert_submit_us
        EncoderOutput = $p.encoder_output_us
        SocketWrite = $p.socket_write_us
        Transport = if ($f.transport_us) { [long]$f.transport_us + $adjust }
        Decode = if ($f.decoded_us) { [long]$f.decoded_us - [long]$f.queue_us }
        Display = if ($f.render_us -and $f.decoded_us) { [long]$f.render_us - [long]$f.decoded_us }
        Total = if ($f.total_us) { [long]$f.total_us + $adjust }
    }
}
foreach ($stage in 'Capture','ConvertSubmit','EncoderOutput','SocketWrite','Transport','Decode','Display','Total') {
    Measure-ProbeLatency $stage @($rows.$stage)
}
