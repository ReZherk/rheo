# Validates relative links, ADR structure and that every crate is documented.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$problems = New-Object System.Collections.Generic.List[string]

$files = Get-ChildItem $root -Recurse -Filter *.md | Where-Object { $_.FullName -notmatch '\\(target|\.git)\\' }
foreach ($file in $files) {
    $text = [IO.File]::ReadAllText($file.FullName)
    # Links inside code are examples, not links.
    $text = [regex]::Replace($text, '(?s)```.*?```|`[^`\r\n]*`', '')
    foreach ($match in [regex]::Matches($text, '\]\(([^)\s]+)\)')) {
        $target = $match.Groups[1].Value
        if ($target -match '^(https?:|mailto:|#)') { continue }
        $path = Join-Path $file.DirectoryName ($target -replace '#.*$', '')
        if (-not (Test-Path -LiteralPath $path)) { $problems.Add("$($file.FullName): broken link $target") }
    }
}

# Patterns avoid accented letters so that this file can stay ASCII.
$sections = 'Contexto', 'Problema', 'Alternativas evaluadas', 'Decisi.n', 'Justificaci.n', 'Consecuencias', 'Riesgos', 'Decisiones relacionadas'
$index = [IO.File]::ReadAllText("$root\docs\adr\README.md")
foreach ($adr in Get-ChildItem "$root\docs\adr" -Filter '0*.md') {
    $text = [IO.File]::ReadAllText($adr.FullName)
    foreach ($section in $sections) {
        if ($text -notmatch "(?m)^## $section\s*$") { $problems.Add("$($adr.Name): missing section $section") }
    }
    if ($text -notmatch '(?m)^- \*\*Estado:\*\*' -or $text -notmatch '(?m)^- \*\*Fecha:\*\*') { $problems.Add("$($adr.Name): missing state or date") }
    if (-not $index.Contains($adr.Name)) { $problems.Add("$($adr.Name): not listed in docs/adr/README.md") }
}

foreach ($package in Get-ChildItem "$root\crates", "$root\apps" -Directory) {
    if (-not (Test-Path "$root\docs\modules\$($package.Name).md")) { $problems.Add("docs/modules/$($package.Name).md is missing") }
}

if ($problems.Count) { $problems | ForEach-Object { Write-Host $_ -ForegroundColor Red }; exit 1 }
Write-Host "$($files.Count) documents checked"
exit 0
