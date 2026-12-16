param([string]$Path, [int]$Seconds = 60)
$player = New-Object System.Media.SoundPlayer $Path
$player.PlayLooping()
Start-Sleep -Seconds $Seconds
$player.Stop()
