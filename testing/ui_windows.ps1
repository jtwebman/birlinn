$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Invoke-BirlinnUiRequest($request) {
    $app = Get-Process -Id $request.pid -ErrorAction Stop
    $handle = $app.MainWindowHandle
    if (!$handle) { return '[]' }
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
    if ($root.Current.ProcessId -ne $request.pid) { throw 'Window ownership changed' }
    $tree = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                         [System.Windows.Automation.Condition]::TrueCondition)
    $items = @()
    $targets = @()
    foreach ($element in $tree) {
        $current = $element.Current
        $r = $current.BoundingRectangle
        if ($current.ProcessId -ne $request.pid -or $current.IsOffscreen -or $current.IsPassword -or
            $r.IsEmpty -or $r.Width -le 0 -or $r.Height -le 0) { continue }
        $role = $current.ControlType.ProgrammaticName.Split('.')[-1]
        $toggle = $null
        $scroll = $null
        $value = $null
        $item = @{name=$current.Name; _rect=@($r.Left, $r.Top, $r.Right, $r.Bottom)}
        if ($element.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)) {
            $role = 'ToggleButton'
            $item.checked = $toggle.Current.ToggleState -eq 'On'
        } elseif ($role -eq 'Edit') {
            $role = 'EditText'
            if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$value)) {
                $item.value = $value.Current.Value
            }
        } elseif ($element.TryGetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern, [ref]$scroll)) {
            $role = 'ListView'
            $item.scrollable = $true
        } elseif (!$item.name) {
            continue
        }
        if ($current.HasKeyboardFocus) { $item.focused = $true }
        if (!$current.IsEnabled) { $item.disabled = $true }
        $item.role = $role
        $items += $item
        if ($request.action -and $item.name -ceq $request.target.name -and $role -ceq $request.target.role) {
            $targets += $element
        }
    }
    if (!$request.action) {
        ConvertTo-Json -InputObject $items -Depth 4 -Compress
        return
    }
    if ($targets.Count -ne 1 -or !$targets[0].Current.IsEnabled) { throw 'Expected one enabled target' }
    $control = $targets[0]
    $action = $request.action
    switch ($action.action) {
        'tap' {
            switch ($request.target.role) {
                'EditText' { $control.SetFocus() }
                'ToggleButton' { $control.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
                default { $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
            }
        }
        'swipe' {
            $pattern = $control.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
            $amount = if ($action.direction -eq 'down') { 'LargeDecrement' } else { 'LargeIncrement' }
            $pattern.Scroll('NoAmount', $amount)
        }
        { $_ -in 'type', 'backspace' } {
            if (!$control.Current.HasKeyboardFocus) { throw 'The editor lost focus' }
            $pattern = $control.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
            $text = $pattern.Current.Value
            if ($action.action -eq 'type') { $text += $action.text }
            elseif ($text.Length) { $text = $text.Substring(0, $text.Length - 1) }
            $pattern.SetValue($text)
        }
        default { throw 'Unsupported desktop action' }
    }
    return '{}'
}

while ($null -ne ($line = [Console]::ReadLine())) {
    try {
        $response = Invoke-BirlinnUiRequest ($line | ConvertFrom-Json)
    } catch {
        $response = ConvertTo-Json -InputObject @{error=$_.Exception.Message} -Compress
    }
    [Console]::WriteLine($response)
}
