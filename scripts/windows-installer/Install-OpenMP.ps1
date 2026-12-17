# Windows PowerShell 5.1. Read only two named entries, never execute the wheel.
param([switch]$VerifyOnly)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$uri = 'https://files.pythonhosted.org/packages/79/69/05addedd727061b61a85b4fd989754edb628b5be1cd5d161727f98cf4d86/intel_openmp-2025.3.0-py2.py3-none-win_amd64.whl'
$wheelHash = '8ff899d01a41b92ffe0e618b221ea633127d16df726086082d381c431c31339d'
$dllHash = '982233366b0afcda1e0f55a0b134097e35b779613f54ddb69e685e6cd06b755f'
$wheel = [IO.Path]::GetTempFileName()
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $uri -OutFile $wheel -TimeoutSec 120
    if ((Get-FileHash -LiteralPath $wheel).Hash -ne $wheelHash) { throw 'Unexpected Intel package digest' }
    $zip = [IO.Compression.ZipFile]::OpenRead($wheel)
    try {
        $license = $zip.GetEntry('intel_openmp-2025.3.0.dist-info/LICENSE.txt')
        $dll = $zip.GetEntry('intel_openmp-2025.3.0.data/data/Library/bin/libiomp5md.dll')
        $stream = $dll.Open()
        try { $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash } finally { $stream.Dispose() }
        if ($hash -ne $dllHash -or !$license.Length) { throw 'Invalid Intel runtime or missing license' }
        if ($VerifyOnly) { return }

        Add-Type -AssemblyName System.Windows.Forms
        $reader = [IO.StreamReader]::new($license.Open(), [Text.Encoding]::GetEncoding(1252))
        try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
        $form = New-Object Windows.Forms.Form
        $form.Text = 'Voxen - Optional Intel OpenMP runtime for translation'
        $form.Width = 760
        $form.Height = 560
        $form.StartPosition = 'CenterScreen'
        $form.TopMost = $true
        $box = New-Object Windows.Forms.RichTextBox
        $box.ReadOnly = $true
        $box.Dock = 'Fill'
        $box.Text = $text
        $buttons = New-Object Windows.Forms.FlowLayoutPanel
        $buttons.Dock = 'Bottom'
        $buttons.Height = 46
        foreach ($label in 'Skip translation', 'Accept license and install Intel OpenMP') {
            $button = New-Object Windows.Forms.Button
            $button.Text = $label
            $button.AutoSize = $true
            $button.DialogResult = if ($label -like 'Skip*') { 'Cancel' } else { 'OK' }
            $buttons.Controls.Add($button)
        }
        $form.Controls.Add($box)
        $form.Controls.Add($buttons)
        try { $accepted = $form.ShowDialog() -eq 'OK' } finally { $form.Dispose() }
        if (!$accepted) { exit 2 }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($license, (Join-Path $PSScriptRoot 'IntelOpenMP-License.txt'), $true)
        [IO.Compression.ZipFileExtensions]::ExtractToFile($dll, (Join-Path $PSScriptRoot 'libiomp5md.dll'), $true)
    } finally { $zip.Dispose() }
} finally { Remove-Item -LiteralPath $wheel -Force }
