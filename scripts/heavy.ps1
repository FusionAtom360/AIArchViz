# Runs a build or test under a lock shared by every worktree of this repo.
#
#   heavy.ps1 <command> [args]              shared: may overlap other shared runs
#   heavy.ps1 -Exclusive <command> [args]   alone: Unreal builds, probes, timing
#
# Shared runs are capped so two workers do not swamp the machine. The locks are
# open file handles, so a killed process releases them.

$command = @($args)
$exclusive = $false
if ($command.Count -gt 0 -and $command[0] -eq '-Exclusive') {
    $exclusive = $true
    $command = @($command | Select-Object -Skip 1)
}
if ($command.Count -eq 0) {
    [Console]::Error.WriteLine('usage: heavy.ps1 [-Exclusive] <command> [args]')
    exit 2
}

$gitDir = (git rev-parse --git-common-dir)
if ($LASTEXITCODE -ne 0) { exit 2 }
$gitDir = (Resolve-Path $gitDir).Path

function Open-Lock($name, $access, $share) {
    $path = Join-Path $gitDir $name
    $told = $false
    while ($true) {
        try {
            return [System.IO.File]::Open($path, 'OpenOrCreate', $access, $share)
        }
        catch [System.IO.IOException] {
            if (-not $told) {
                [Console]::Error.WriteLine("heavy: waiting for $name")
                $told = $true
            }
            Start-Sleep -Seconds 5
        }
    }
}

# A waiting exclusive run holds the gate, so new shared runs queue behind it.
$gate = Open-Lock 'heavy.gate' 'ReadWrite' 'None'
if ($exclusive) {
    $lock = Open-Lock 'heavy.lock' 'ReadWrite' 'None'
}
else {
    $lock = Open-Lock 'heavy.lock' 'Read' 'Read'
    $gate.Close()
    if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '8' }
    if (-not $env:RUST_TEST_THREADS) { $env:RUST_TEST_THREADS = '8' }
    if (-not $env:NEXTEST_TEST_THREADS) { $env:NEXTEST_TEST_THREADS = '8' }
}

$code = 1
try {
    $program = $command[0]
    $rest = @($command | Select-Object -Skip 1)
    & $program @rest
    $code = $LASTEXITCODE
}
finally {
    $lock.Close()
    $gate.Close()
}
exit $code
