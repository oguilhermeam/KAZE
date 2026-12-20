param(
    [string]$Exe = "$PSScriptRoot\target\release\kaze.exe",
    [int]$Runs = 3,
    [int]$Seconds = 10
)
$ErrorActionPreference = "Stop"
if (Test-Path "$env:APPDATA\kaze\recovery\*.kaze") {
    throw 'Restore your recovery boards before testing an empty window.'
}
for ($n = 1; $n -le $Runs; $n++) {
    $p = Start-Process -FilePath $Exe -WindowStyle Hidden -PassThru
    try {
        Start-Sleep -Seconds 5
        $p.Refresh()
        if ($p.HasExited -or $p.MainWindowTitle -ne "KAZE") { throw "Window unavailable" }
        $cpu = $p.TotalProcessorTime
        $samples = for ($k=0; $k -lt $Seconds; $k++) {
            Start-Sleep -Seconds 1
            $p.Refresh()
            if ($p.HasExited) { throw "KAZE exited during the test" }
            $p.WorkingSet64
        }
        $stats = $samples | Measure-Object -Average -Maximum -Minimum
        [pscustomobject]@{
            Run = $n
            MeanMB = [math]::Round($stats.Average / 1000000, 2)
            MinMB = [math]::Round($stats.Minimum / 1000000, 2)
            MaxMB = [math]::Round($stats.Maximum / 1000000, 2)
            PeakSinceLaunchMB = [math]::Round($p.PeakWorkingSet64 / 1000000, 2)
            PrivateCommitMB = [math]::Round($p.PrivateMemorySize64 / 1000000, 2)
            CpuMs = ($p.TotalProcessorTime - $cpu).TotalMilliseconds
        }
    } finally {
        if (!$p.HasExited) { [void]$p.CloseMainWindow() }
    }
}



