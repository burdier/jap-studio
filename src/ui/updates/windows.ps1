# Embedded in Jap. All paths and the digest travel as data, never as commands.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = [IO.Path]::GetFullPath($env:JAP_ROOT)
$stage = [IO.Path]::GetFullPath($env:JAP_STAGE)
$archive = [IO.Path]::Combine($stage, 'package.zip')
$next = [IO.Path]::Combine($stage, 'JapStudio-Windows-x64')
$old = [IO.Path]::Combine($stage, 'previous')
$exe = 'jap-studio.exe'
$parent = [IO.Path]::GetDirectoryName($root)
$hashes = @{}
$sha = [Security.Cryptography.SHA256]::Create()

function Digest($stream) {
    try { [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '') }
    finally { $stream.Dispose() }
}
function Plain($path) {
    if ([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint) { throw 'Link' }
}
function Layout($dir) {
    Plain $dir
    $allow = @('LICENSE', 'README.md', 'assets', $exe)
    foreach ($item in [IO.Directory]::GetFileSystemEntries($dir)) {
        Plain $item
        if ($allow -notcontains [IO.Path]::GetFileName($item)) { throw 'Custom directory' }
    }
    foreach ($name in @('LICENSE', 'README.md', $exe)) {
        if (![IO.File]::Exists([IO.Path]::Combine($dir, $name))) { throw 'Missing file' }
    }
    foreach ($name in @('assets\scripts', 'assets\themes')) {
        $path = [IO.Path]::Combine($dir, $name)
        Plain $path
        if (![IO.Directory]::Exists($path)) { throw 'Missing directory' }
    }
}
function CheckTree($dir) {
    Plain $dir
    foreach ($path in [IO.Directory]::GetFileSystemEntries($dir)) {
        Plain $path
        if ([IO.Directory]::Exists($path)) { CheckTree $path; continue }
        if (!$hashes.ContainsKey($path) -or (Digest ([IO.File]::OpenRead($path))) -ne $hashes[$path]) {
            throw 'Staged file changed'
        }
        $hashes.Remove($path)
    }
}
function Unpack($zip) {
    $seen = @{}
    $bytes = 0L
    $buffer = [byte[]]::new(65536)
    if ($zip.Entries.Count -gt 16384) { throw 'Too many entries' }
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName.Replace('\','/')
        if (!$name.StartsWith('JapStudio-Windows-x64/', [StringComparison]::Ordinal)) { throw 'Root' }
        $relative = $name.TrimEnd('/')
        foreach ($part in $relative.Split('/')) {
            if (!$part -or $part -match '[<>:"|?*\x00-\x1f]|[. ]$|^(CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9])(\.|$)') {
                throw 'Unsafe name'
            }
        }
        $target = [IO.Path]::GetFullPath([IO.Path]::Combine($stage, $relative))
        if ($target -ne $next -and !$target.StartsWith(($next + '\'), [StringComparison]::OrdinalIgnoreCase)) {
            throw ('Outside package: ' + $target + ' vs ' + $next)
        }
        if ($seen.ContainsKey($target)) { throw 'Duplicate' }
        $attr = [int]$entry.ExternalAttributes
        if ((($attr -shr 16) -band 61440) -eq 40960 -or ($attr -band 1024) -ne 0) {
            throw ('Link attributes: ' + $attr)
        }
        $seen[$target] = $true
        if ($name.EndsWith('/')) {
            [void][IO.Directory]::CreateDirectory($target)
            continue
        }
        $bytes += $entry.Length
        if ($bytes -gt 1GB) { throw 'Expansion limit' }
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
        $source = $entry.Open()
        try {
            $dest = [IO.File]::Open($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
            try {
                while (($n = $source.Read($buffer, 0, $buffer.Length)) -gt 0) {
                    if ($dest.Position + $n -gt $entry.Length) { throw 'Expansion limit' }
                    $dest.Write($buffer, 0, $n)
                }
                if ($dest.Position -ne $entry.Length) { throw 'Truncated' }
            } finally { $dest.Dispose() }
        } finally { $source.Dispose() }
        $hashes[$target] = Digest ([IO.File]::OpenRead($target))
    }
}
function CheckProgram($path) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($path))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'Missing MZ' }
        $reader.BaseStream.Position = 60
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw 'Expected Windows x64'
        }
    } finally { $reader.Dispose() }
}
function Launch([bool]$restored) {
    $info = [Diagnostics.ProcessStartInfo]::new([IO.Path]::Combine($root, $exe))
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    foreach ($key in @('JAP_ROOT','JAP_STAGE','JAP_SHA256','JAP_OWNER')) { $info.EnvironmentVariables.Remove($key) }
    $info.EnvironmentVariables.Remove('JAP_UPDATE_RESTORED')
    if ($restored) { $info.EnvironmentVariables['JAP_UPDATE_RESTORED'] = '1' }
    $info.EnvironmentVariables['JAP_UPDATE_START'] = [string]$true
    [Diagnostics.Process]::Start($info)
}

try {
    $owner = [Diagnostics.Process]::GetProcessById([int]$env:JAP_OWNER)
    [void]$owner.Handle
    if ([IO.Path]::GetDirectoryName($stage) -ne $parent) { throw 'Different volume' }
    Plain $parent
    Plain $stage
    Layout $root
    $originalDigest = Digest ([IO.File]::OpenRead([IO.Path]::Combine($root, $exe)))
    $lockPath = $root + '.jap-update.lock'
    $lock = [IO.FileStream]::new($lockPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write,
        [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    # A parent running PowerShell 7 can export an incompatible module search path.
    # Resolve both modules from the Windows PowerShell installation itself.
    Import-Module ([IO.Path]::Combine($PSHOME, 'Modules\Microsoft.PowerShell.Security\Microsoft.PowerShell.Security.psd1'))
    Import-Module ([IO.Path]::Combine($PSHOME, 'Modules\Microsoft.PowerShell.Utility\Microsoft.PowerShell.Utility.psd1'))
    Add-Type -AssemblyName System.IO.Compression
    $sourceFile = [IO.File]::OpenRead($archive)
    try {
        $digest = [BitConverter]::ToString($sha.ComputeHash($sourceFile)).Replace('-', '')
        if ($digest -ne $env:JAP_SHA256) { throw 'Digest mismatch' }
        $sourceFile.Position = 0
        $zip = [IO.Compression.ZipArchive]::new($sourceFile, [IO.Compression.ZipArchiveMode]::Read)
        try { Unpack $zip } finally { $zip.Dispose() }
    } finally { $sourceFile.Dispose() }
    Layout $next
    CheckProgram ([IO.Path]::Combine($next,$exe))
    $current = Get-AuthenticodeSignature -LiteralPath ([IO.Path]::Combine($root,$exe))
    $future = Get-AuthenticodeSignature -LiteralPath ([IO.Path]::Combine($next,$exe))
    if ($future.Status -notin @('Valid','NotSigned') -or
        ($current.Status -ne 'NotSigned' -and ($current.Status -ne 'Valid' -or
         $future.Status -ne 'Valid' -or $future.SignerCertificate.Thumbprint -ne $current.SignerCertificate.Thumbprint))) {
        throw 'Publisher mismatch'
    }
    [IO.File]::Delete($archive)
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    if ($_.Exception -is [IO.IOException] -or $_.Exception -is [UnauthorizedAccessException]) {
        [Console]::WriteLine('DISK')
    } else { [Console]::WriteLine('INVALID') }
    exit 1
}

[Console]::WriteLine('READY')
if ([Console]::ReadLine() -cne 'APPLY') { exit 0 }
if (!$owner.WaitForExit(90000)) { exit 1 }
$moved = $false
$switched = $false
if ((Digest ([IO.File]::OpenRead([IO.Path]::Combine($root, $exe)))) -ne $originalDigest) { exit 1 }
try {
    Plain $parent
    Plain $stage
    Layout $root
    Layout $next
    CheckTree $next
    if ($hashes.Count -ne 0) { throw 'Missing payload' }
    [IO.Directory]::Move($root, $old)
    $moved = $true
    [IO.Directory]::Move($next, $root)
    $switched = $true
    $app = Launch $false
    if ($app.WaitForExit(5000) -and $app.ExitCode -ne 0) { throw 'Startup failed' }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    # Preserve both copies. Never terminate a process or overwrite another tree.
    if ($moved) {
        if ($switched) {
            [IO.Directory]::Move($root, [IO.Path]::Combine($stage, 'failed'))
        }
        [IO.Directory]::Move($old, $root)
    }
    if ((Digest ([IO.File]::OpenRead([IO.Path]::Combine($root, $exe)))) -eq $originalDigest) {
        [void](Launch $true)
    }
    exit 1
} finally { $lock.Dispose() }
