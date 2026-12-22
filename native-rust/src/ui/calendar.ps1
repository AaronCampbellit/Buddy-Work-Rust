# Read only the six weeks visible in the mini calendar. Never start or quit Outlook.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
try {
    $outlook = [Runtime.InteropServices.Marshal]::GetActiveObject('Outlook.Application')
} catch { exit 2 }
try {
    $from = [datetime]::new(GRID_START)
    $until = $from.AddDays(WINDOW_DAYS)
    $selected = [datetime]::new(SELECTED_DAY)
    $items = $outlook.Session.GetDefaultFolder(9).Items
    $items.Sort('[Start]')
    $items.IncludeRecurrences = $true
    $filter = "[Start] < '$($until.ToString('g'))' AND [End] >= '$($from.ToString('g'))'"
    $appointments = $items.Restrict($filter)
    $events = [Collections.Generic.List[object]]::new()
    $event = $appointments.GetFirst()
    $invariant = [cultureinfo]::InvariantCulture
    while ($null -ne $event -and $events.Count -lt 600) {
        $start = [datetime]$event.Start
        $end = [datetime]$event.End
        if ($start -ge $until) { break }
        $last = if ($end -gt $start) { $end.AddTicks(-1) } else { $start }
        $subject = [string]$event.Subject
        if (!$subject) { $subject = '(No subject)' }
        if ($event.AllDayEvent) {
            $when = 'All day'
            if ($last.Date -gt $start.Date) { $when += '   ' + $start.ToString('MMM d') + ' - ' + $last.ToString('MMM d') }
        } else {
            $when = $start.ToString('t') + ' - ' + $end.ToString('t')
            if ($end.Date -ne $start.Date) { $when = $start.ToString('MMM d') + ' ' + $start.ToString('t') + ' - ' + $end.ToString('MMM d') + ' ' + $end.ToString('t') }
        }
        # Reading every Body across six weeks is particularly slow with Exchange.
        # Fetch descriptions for the requested day only, then cache them in Buddy.
        $body = $null
        if ($start.Date -le $selected -and $last.Date -ge $selected) {
            try { $body = [string]$event.Body } catch { $body = 'Outlook did not allow access to this description.' }
            if ($body.Length -gt 16384) { $body = $body.Substring(0,16384) + ' [truncated]' }
        }
        $events.Add(@{
            id=[string]$event.EntryID
            ends=[long]$end.ToString('yyyyMMddHHmmss',$invariant)
            first=[int]$start.ToString('yyyyMMdd',$invariant)
            last=[int]$last.ToString('yyyyMMdd',$invariant)
            subject=$subject; when=$when; location=[string]$event.Location; body=$body
        })
        $event = $appointments.GetNext()
    }
    [Console]::Write((@{more=($null -ne $event -and $events.Count -eq 600);events=$events} | ConvertTo-Json -Depth 4 -Compress))
} catch { exit 3 }
