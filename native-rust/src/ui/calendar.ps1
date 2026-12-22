# Local, read-only Classic Outlook automation. Never start or quit Outlook.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
try {
    $outlook = [Runtime.InteropServices.Marshal]::GetActiveObject('Outlook.Application')
} catch { exit 2 }
try {
    $from = [DateTime]::Today.AddDays(7 * WEEK_OFFSET)
    $until = $from.AddDays(7)
    $items = $outlook.Session.GetDefaultFolder(9).Items
    $items.Sort('[Start]')
    $items.IncludeRecurrences = $true
    $filter = "[Start] < '$($until.ToString('g'))' AND [End] > '$($from.ToString('g'))'"
    $appointments = $items.Restrict($filter)
    $events = [Collections.Generic.List[object]]::new()
    $event = $appointments.GetFirst()
    while ($null -ne $event -and $events.Count -lt 250) {
        $start = [datetime]$event.Start
        $end = [datetime]$event.End
        if ($start -ge $until) { break }
        $subject = [string]$event.Subject
        if (!$subject) { $subject = '(No subject)' }
        $when = $start.ToString('ddd MMM d')
        if ($event.AllDayEvent) {
            if ($end.Date -gt $start.Date.AddDays(1)) { $when += ' - ' + $end.AddDays(-1).ToString('MMM d') }
            $when += '   All day'
        } else {
            $when += '   ' + $start.ToString('t') + ' - '
            if ($end.Date -ne $start.Date) { $when += $end.ToString('ddd MMM d ') }
            $when += $end.ToString('t')
        }
        try { $body = [string]$event.Body } catch { $body = 'Outlook did not allow access to this description.' }
        if ($body.Length -gt 32768) { $body = $body.Substring(0,32768) + ' [truncated]' }
        $events.Add(@{subject=$subject; when=$when; location=[string]$event.Location; body=$body})
        $event = $appointments.GetNext()
    }
    $range = $from.ToString('MMM d') + ' - ' + $until.AddDays(-1).ToString('MMM d, yyyy')
    if ($null -ne $event -and $events.Count -eq 250) { $range += ' (first 250)' }
    [Console]::Write((@{range=$range;events=$events} | ConvertTo-Json -Depth 4 -Compress))
} catch { exit 3 }
