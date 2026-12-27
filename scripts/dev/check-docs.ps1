#requires -Version 5.1
<#
.SYNOPSIS
  Cross-check the Gelv design docs against public exports, required token keys and links.
.DESCRIPTION
  Repeatable guard for engineering-foundation.md section 6:
  1. The 106 required token keys (gelv/theme/src/role.rs STANDARD_ROLES, also exposed by
     gelv/ui/src/tokens.rs) must appear as full key strings in docs/design/liyunian-gelv/*.md.
  2. Root exports of gelv_ui (gelv/ui/src/lib.rs) and gelv_components
     (gelv/components/src/lib.rs) must appear as backticked identifiers in the design docs.
     ExportAliases / ExportAllowMissing are explicit escape hatches; keep them empty when possible.
  3. The 26 kernel component names must match the component/root exports and the ### headings
     of kernel-components.md.
  4. Relative markdown links in the design docs (including README) must resolve, and README
     must link every design document.
  Exit code 0 = pass, 1 = at least one problem. Output is ASCII English for console safety.
  This script does not build or run Cargo; it only reads repository text files.
#>
param(
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$docsDir = Join-Path $RepoRoot 'docs\design\liyunian-gelv'
$rolePath = Join-Path $RepoRoot 'gelv\theme\src\role.rs'
$tokensPath = Join-Path $RepoRoot 'gelv\ui\src\tokens.rs'
$uiLibPath = Join-Path $RepoRoot 'gelv\ui\src\lib.rs'
$compLibPath = Join-Path $RepoRoot 'gelv\components\src\lib.rs'

$ExpectedRoleCount = 106
$KernelComponents = @(
    'Text', 'Icon', 'Image', 'Surface', 'Divider', 'Button', 'IconButton',
    'TextField', 'TextArea', 'Checkbox', 'RadioGroup', 'Switch', 'Select',
    'Tabs', 'ListRow', 'ScrollArea', 'VirtualList', 'SplitPane',
    'Tooltip', 'Menu', 'Popover', 'Dialog', 'Toast', 'Spinner', 'Progress', 'Badge'
)

# Export names documented under a different identifier: export name -> documented identifier.
$ExportAliases = @{}
# Export names temporarily allowed to be undocumented. Prefer fixing the docs or adding an alias.
$ExportAllowMissing = New-Object 'System.Collections.Generic.HashSet[string]'

$script:problems = New-Object 'System.Collections.Generic.List[string]'
function Add-Problem([string]$message) {
    [void]$script:problems.Add($message)
}
function Read-Text([string]$path) {
    return [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::UTF8)
}
function New-IdentifierSet {
    return New-Object 'System.Collections.Generic.HashSet[string]'
}
function Remove-RustComments([string]$text) {
    $text = [regex]::Replace($text, '/\*.*?\*/', '', [System.Text.RegularExpressions.RegexOptions]::Singleline)
    $text = [regex]::Replace($text, '(?m)//.*$', '')
    return $text
}
function Get-BacktickIdentifiers([string]$text) {
    $set = New-IdentifierSet
    foreach ($m in [regex]::Matches($text, '`([^`\r\n]+)`')) {
        foreach ($id in [regex]::Matches($m.Groups[1].Value, '[A-Za-z_][A-Za-z0-9_]*')) {
            [void]$set.Add($id.Value)
        }
    }
    return ,$set
}
function Get-RootExports([string]$text) {
    $set = New-IdentifierSet
    $clean = Remove-RustComments $text
    foreach ($m in [regex]::Matches($clean, 'pub\s+use\s+([^;]+);')) {
        $stmt = ([regex]::Replace($m.Groups[1].Value, '\s+', ' ')).Trim()
        $brace = [regex]::Match($stmt, '\{([^}]*)\}')
        if ($brace.Success) { $items = $brace.Groups[1].Value -split ',' } else { $items = @($stmt) }
        foreach ($raw in $items) {
            $item = $raw.Trim()
            if ([string]::IsNullOrEmpty($item) -or $item -eq '*') { continue }
            $alias = [regex]::Match($item, '\bas\s+([A-Za-z_][A-Za-z0-9_]*)\s*$')
            if ($alias.Success) {
                $name = $alias.Groups[1].Value
            } else {
                $parts = $item -split '::'
                $name = $parts[$parts.Length - 1].Trim()
            }
            if ($name -match '^[A-Za-z_][A-Za-z0-9_]*$') { [void]$set.Add($name) }
        }
    }
    return ,$set
}

# ---- read design docs ----
if (-not (Test-Path -LiteralPath $docsDir)) {
    Write-Host ('[check-docs] FAIL: docs dir not found: {0}' -f $docsDir)
    exit 1
}
$docFiles = @(Get-ChildItem -LiteralPath $docsDir -Filter '*.md' | Sort-Object Name)
$allDocs = ''
foreach ($file in $docFiles) { $allDocs += "`n" + (Read-Text $file.FullName) }
$backtickIds = Get-BacktickIdentifiers $allDocs

# ---- 1. required token keys ----
$roleText = Read-Text $rolePath
$start = $roleText.IndexOf('const STANDARD_ROLES')
if ($start -lt 0) {
    Add-Problem 'gelv/theme/src/role.rs: const STANDARD_ROLES not found'
    $roleKeys = New-IdentifierSet
} else {
    $end = $roleText.IndexOf('];', $start)
    $block = $roleText.Substring($start, $end - $start)
    $roleKeys = New-IdentifierSet
    foreach ($m in [regex]::Matches($block, '\(\s*"([a-z0-9.]+)"')) { [void]$roleKeys.Add($m.Groups[1].Value) }
}
if ($roleKeys.Count -ne $ExpectedRoleCount) {
    Add-Problem ('gelv/theme/src/role.rs: expected {0} required token keys, parsed {1}' -f $ExpectedRoleCount, $roleKeys.Count)
}
$tokensText = Read-Text $tokensPath
$tokenKeys = New-IdentifierSet
foreach ($m in [regex]::Matches($tokensText, '\b[A-Z][A-Z0-9_]*\s*=>\s*"([a-z0-9.]+)"')) { [void]$tokenKeys.Add($m.Groups[1].Value) }
if ($tokenKeys.Count -ne $ExpectedRoleCount) {
    Add-Problem ('gelv/ui/src/tokens.rs: expected {0} token handles, parsed {1}' -f $ExpectedRoleCount, $tokenKeys.Count)
}
foreach ($key in ($roleKeys | Sort-Object)) {
    if (-not $tokenKeys.Contains($key)) { Add-Problem ('token key {0} is in gelv/theme roles but missing from gelv/ui/src/tokens.rs' -f $key) }
    if (-not $allDocs.Contains($key)) { Add-Problem ('token key {0} does not appear as a full key in design docs' -f $key) }
}
foreach ($key in ($tokenKeys | Sort-Object)) {
    if (-not $roleKeys.Contains($key)) { Add-Problem ('token key {0} is in gelv/ui/src/tokens.rs but missing from gelv/theme roles' -f $key) }
}

# ---- 2. root exports ----
$uiExports = Get-RootExports (Read-Text $uiLibPath)
$compExports = Get-RootExports (Read-Text $compLibPath)
foreach ($name in ($uiExports | Sort-Object)) {
    if ($backtickIds.Contains($name)) { continue }
    if ($ExportAliases.ContainsKey($name) -and $backtickIds.Contains($ExportAliases[$name])) { continue }
    if ($ExportAllowMissing.Contains($name)) { continue }
    Add-Problem ("gelv_ui root export '{0}' is not a backticked identifier in design docs" -f $name)
}
foreach ($name in ($compExports | Sort-Object)) {
    if ($backtickIds.Contains($name)) { continue }
    if ($ExportAliases.ContainsKey($name) -and $backtickIds.Contains($ExportAliases[$name])) { continue }
    if ($ExportAllowMissing.Contains($name)) { continue }
    Add-Problem ("gelv_components root export '{0}' is not a backticked identifier in design docs" -f $name)
}

# ---- 3. 26 kernel components ----
$kernelPath = Join-Path $docsDir 'kernel-components.md'
$kernelHeadings = New-IdentifierSet
if (Test-Path -LiteralPath $kernelPath) {
    $kernelText = Read-Text $kernelPath
    foreach ($m in [regex]::Matches($kernelText, '(?m)^###\s+([A-Za-z][A-Za-z0-9]*)\s*$')) { [void]$kernelHeadings.Add($m.Groups[1].Value) }
} else {
    Add-Problem 'kernel-components.md not found'
}
foreach ($name in $KernelComponents) {
    if (-not $kernelHeadings.Contains($name)) { Add-Problem ("kernel component '{0}' has no ### section in kernel-components.md" -f $name) }
    if (-not ($uiExports.Contains($name) -or $compExports.Contains($name))) { Add-Problem ("kernel component '{0}' is not a gelv_ui/gelv_components root export" -f $name) }
    if (-not $backtickIds.Contains($name)) { Add-Problem ("kernel component '{0}' is not a backticked identifier in design docs" -f $name) }
}
foreach ($heading in ($kernelHeadings | Sort-Object)) {
    if ($KernelComponents -notcontains $heading) { Add-Problem ("unexpected ### component heading '{0}' in kernel-components.md" -f $heading) }
}

# ---- 4. relative markdown links and README index ----
$linkCount = 0
$readmeLinks = New-IdentifierSet
$readmePath = [System.IO.Path]::GetFullPath((Join-Path $docsDir 'README.md'))
foreach ($file in $docFiles) {
    $text = Read-Text $file.FullName
    foreach ($m in [regex]::Matches($text, '\]\(([^)\r\n]+)\)')) {
        $raw = $m.Groups[1].Value.Trim()
        if ($raw.StartsWith('<') -and $raw.EndsWith('>')) { $raw = $raw.Substring(1, $raw.Length - 2) }
        if ($raw -match '^[A-Za-z][A-Za-z0-9+.-]*:') { continue }
        $target = ($raw -split '#')[0]
        if ([string]::IsNullOrWhiteSpace($target)) { continue }
        $linkCount++
        $resolved = [System.IO.Path]::GetFullPath((Join-Path $file.DirectoryName $target))
        if (-not (Test-Path -LiteralPath $resolved)) {
            Add-Problem ("broken link in {0}: {1}" -f $file.Name, $raw)
            continue
        }
        if ($file.FullName -eq $readmePath) { [void]$readmeLinks.Add($resolved) }
    }
}
foreach ($file in $docFiles) {
    if ($file.Name -eq 'README.md') { continue }
    if (-not $readmeLinks.Contains($file.FullName)) { Add-Problem ('README.md index does not link design doc {0}' -f $file.Name) }
}

$summary = '[check-docs] checked {0} design docs, {1} token keys, {2} gelv_ui exports, {3} gelv_components exports, {4} kernel components, {5} links' -f $docFiles.Count, $roleKeys.Count, $uiExports.Count, $compExports.Count, $KernelComponents.Count, $linkCount
Write-Host $summary
if ($script:problems.Count -eq 0) {
    Write-Host '[check-docs] PASS'
    exit 0
}
foreach ($p in $script:problems) { Write-Host ('[check-docs] FAIL: {0}' -f $p) }
Write-Host ('[check-docs] FAILED with {0} problem(s)' -f $script:problems.Count)
exit 1
