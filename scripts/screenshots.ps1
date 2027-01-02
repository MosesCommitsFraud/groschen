# Starts the app with made-up receipts in different views, then its setup window in every state, and takes a picture
# of each window.
param([string]$App, [string]$Out = "bilder")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null

. (Join-Path $PSScriptRoot "shot.ps1")

$views = @(
    @("uebersicht-hell", "admin", "light", "1440x900", "home"),
    @("uebersicht-dunkel", "person", "dark", "1200x800", "home"),
    @("schmal-uebersicht", "person", "light", "480x760", "home"),
    @("befehle", "admin", "dark", "1440x900", "palette"),
    @("pruefen", "admin", "light", "1440x900", "review"),
    @("leiste-schmal", "admin", "dark", "1200x800", "folded"),
    @("person-hell", "person", "light", "1440x900", "question"),
    @("person-dunkel", "person", "dark", "1440x900", "doubt"),
    @("admin-hell", "admin", "light", "1440x900", "foreign"),
    @("admin-dunkel", "admin", "dark", "1440x900", "question"),
    @("admin-liste", "admin", "light", "1440x900", "list"),
    @("neuer-beleg", "admin", "dark", "1440x900", "add"),
    @("nach-reise", "admin", "dark", "1200x800", "trip-list"),
    @("filter", "admin", "light", "1440x900", "filter"),
    @("mittel", "person", "light", "1000x760", "question"),
    @("laptop", "admin", "light", "1280x800", "question"),
    @("klein", "admin", "dark", "820x700", "doubt"),
    @("schmal-liste", "person", "light", "480x760", "list"),
    @("schmal-beleg", "person", "dark", "480x760", "doubt"),
    @("reise-hell", "admin", "light", "1440x900", "trip"),
    @("reise-dunkel", "person", "dark", "1200x800", "trip"),
    @("ablegen", "person", "light", "1440x900", "drop"),
    @("diktat", "person", "dark", "1200x800", "compose"),
    @("e-rechnung", "person", "light", "1440x900", "invoice"),
    @("ausfuellen", "person", "light", "1440x900", "fill"),
    @("auswahl", "admin", "light", "1440x900", "several"),
    @("zusammenstellen", "admin", "dark", "1440x900", "export"),
    @("auszahlen", "admin", "light", "1440x900", "payouts"),
    @("fragen-hell", "admin", "light", "1440x900", "ask"),
    @("fragen-dunkel", "person", "dark", "1200x800", "told"),
    @("antwort", "admin", "light", "1440x900", "told"),
    @("schmal-antwort", "person", "light", "480x760", "told"),
    @("monat-hell", "admin", "light", "1440x900", "month-end"),
    @("monat-dunkel", "admin", "dark", "1200x800", "month-end"),
    @("beleg-fuer", "admin", "light", "1440x900", "add-for"),
    @("ausgezahlt", "admin", "dark", "1200x800", "paid"),
    @("abgelehnt", "admin", "light", "1440x900", "rejected"),
    @("personen", "admin", "light", "1200x800", "people"),
    @("person", "admin", "dark", "1200x800", "person"),
    @("einladen", "admin", "light", "1200x800", "invite"),
    @("listen", "admin", "dark", "1200x800", "lists"),
    @("spesensaetze", "admin", "light", "1200x800", "rates"),
    @("spesensatz", "admin", "dark", "1200x800", "rate"),
    @("schmal-spesensatz", "admin", "light", "480x760", "rate"),
    @("einstellungen", "admin", "light", "1200x800", "settings"),
    @("darstellung-hell", "admin", "light", "1440x900", "look"),
    @("darstellung-dunkel", "person", "dark", "1200x800", "look"),
    @("schmal-darstellung", "person", "light", "480x760", "look"),
    @("grosse-schrift", "admin", "light", "1200x800", "large"),
    @("grosse-schrift-beleg", "admin", "dark", "1440x900", "large-list"),
    @("einstellungen-suche", "admin", "dark", "1200x800", "find"),
    @("zugang", "person", "dark", "1200x800", "access"),
    @("geraete", "person", "light", "1200x800", "devices"),
    @("ki", "admin", "dark", "1200x800", "ai"),
    @("ki-hell", "person", "light", "1200x800", "ai"),
    @("speicher", "admin", "light", "1200x800", "storage"),
    @("verwaltung", "admin", "light", "1200x1000", "company"),
    @("tastatur", "admin", "dark", "1200x800", "keys"),
    @("ueber", "person", "light", "1200x800", "about"),
    @("ueber-dunkel", "admin", "dark", "1440x900", "about"),
    @("laden", "person", "light", "1200x800", "busy"),
    @("leer", "person", "light", "1100x760", "empty"),
    @("verbinden", "person", "light", "1100x760", "connect"),
    @("warten", "person", "dark", "1100x760", "waiting")
)

$bad = 0
# Starts the app the way the environment says and takes the picture of its window.
function Snap([string]$Name, [string[]]$More) {
    $log = Join-Path $Out "$Name.log"
    $start = @{ FilePath = $App; PassThru = $true; RedirectStandardError = $log }
    # Windows PowerShell does not take an empty list
    if ($More) { $start.ArgumentList = $More }
    $p = Start-Process @start
    for ($i = 0; $i -lt 150; $i++) {
        Start-Sleep -Milliseconds 200
        $p.Refresh()
        if ($p.HasExited -or $p.MainWindowHandle -ne 0) { break }
    }
    if ($p.HasExited -or $p.MainWindowHandle -eq 0) {
        Write-Host "${Name}: no window"; Get-Content $log | Write-Host; $script:bad++
        if (-not $p.HasExited) { $p.Kill() }
        return
    }
    Start-Sleep -Milliseconds 2500
    $size = [Shot]::Take($p.MainWindowHandle, (Join-Path (Resolve-Path $Out) "$Name.png"))
    Write-Host "${Name}: $size"
    if ($size -match "empty") { $script:bad++; Get-Content $log | Write-Host }
    $p.Kill(); $p.WaitForExit()
    if ((Get-Item $log).Length -eq 0) { Remove-Item $log }
}

foreach ($v in $views) {
    $env:GROSCHEN_DEMO = $v[1]; $env:GROSCHEN_THEME = $v[2]; $env:GROSCHEN_SIZE = $v[3]; $env:GROSCHEN_VIEW = $v[4]
    Snap $v[0]
}

# The setup window is the same program started with --setup. Asked for a state, it stays in it.
"GROSCHEN_DEMO", "GROSCHEN_SIZE", "GROSCHEN_VIEW" | ForEach-Object { Remove-Item "Env:$_" -ErrorAction SilentlyContinue }
foreach ($state in "ready", "update", "again", "installing", "done", "failed") {
    foreach ($theme in @("light", "hell"), @("dark", "dunkel")) {
        # these two differ from "ready" in their words only
        if ($theme[0] -eq "dark" -and $state -in "update", "again") { continue }
        $env:GROSCHEN_SETUP_VIEW = $state; $env:GROSCHEN_THEME = $theme[0]
        Snap "setup-$state-$($theme[1])" @("--setup")
    }
}
Remove-Item Env:GROSCHEN_SETUP_VIEW
if ($bad) { throw "$bad views without a picture" }
