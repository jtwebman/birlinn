# Exercise a disposable 10,000-book reading list or the single-label control through Windows UI Automation.
param([Parameter(Mandatory)][string]$Exe, [switch]$Label)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Wait-ReadingElement([string]$Name) {
    $timeout = [Diagnostics.Stopwatch]::StartNew()
    $match = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    do {
        if ($app.HasExited) { throw 'The reading list exited.' }
        $app.Refresh()
        if ($app.MainWindowHandle -ne [IntPtr]::Zero) {
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
                $found = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $match)
                if ($found) { return $found }
            } catch [System.Windows.Automation.ElementNotAvailableException] {
                # A filter update can replace the previous row while we are querying it.
            }
        }
        Start-Sleep -Milliseconds 100
    } while ($timeout.Elapsed.TotalSeconds -lt 10)
    throw "Missing accessible element '$Name'."
}

function Invoke-ReadingToggle([string]$Name) {
    $element = Wait-ReadingElement $Name
    $pattern = $element.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $pattern.Toggle()
}

# Only query the window belonging to the process started here.
$app = Start-Process -FilePath (Resolve-Path -LiteralPath $Exe).Path -PassThru -WindowStyle Normal
try {
    if ($Label) {
        $null = Wait-ReadingElement 'Reading list'
        Write-Output 'Passed the UI Automation check for the single label.'
        return
    }
    $null = Wait-ReadingElement '2500 read'
    $search = Wait-ReadingElement 'Search books'
    $value = $search.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue("missing book")
    $null = Wait-ReadingElement 'No matching books'
    $value.SetValue("North of June")
    $null = Wait-ReadingElement '5. North of June, Mina Hart'
    if ($value.Current.Value -ne "North of June") { throw 'Search value mismatch.' }
    $value.SetValue("")
    $null = Wait-ReadingElement '1. Salt and Stars, Ada Reed'
    Invoke-ReadingToggle '1. Salt and Stars, Ada Reed'
    $null = Wait-ReadingElement '2499 read'
    Invoke-ReadingToggle 'Finished'
    $null = Wait-ReadingElement '5. North of June, Mina Hart'
    $finished = Wait-ReadingElement 'Finished'
    $toggle = $finished.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) {
        throw 'The Finished filter did not report its active state.'
    }
    Write-Output 'Passed UI Automation checks for the search field, book toggle, count and Finished filter.'
} finally {
    if (!$app.HasExited) {
        $null = $app.CloseMainWindow()
        if (!$app.WaitForExit(5000)) { $app.Kill() }
    }
}
