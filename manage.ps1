Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$dataDir  = Join-Path $env:USERPROFILE ".cdf"
$dataFile = Join-Path $dataDir "favorites.json"

if (-not (Test-Path $dataDir)) { New-Item -ItemType Directory -Path $dataDir -Force | Out-Null }

# Script-scoped list avoids PS5 function-return unrolling issues
$script:favList = [System.Collections.ArrayList]::new()

if (Test-Path $dataFile) {
    $raw = Get-Content $dataFile -Raw | ConvertFrom-Json
    foreach ($item in @($raw)) {
        [void]$script:favList.Add([PSCustomObject]@{ name = $item.name; path = $item.path })
    }
}

function Save-Favorites {
    if ($script:favList.Count -eq 0) {
        '[]' | Set-Content $dataFile -Encoding UTF8
    } else {
        @($script:favList | ForEach-Object {
            [PSCustomObject]@{ name = $_.name; path = $_.path }
        }) | ConvertTo-Json | Set-Content $dataFile -Encoding UTF8
    }
}

# ---- Form ---------------------------------------------------------------
$form = New-Object System.Windows.Forms.Form
$form.Text            = "cdf - Manage Favorites"
$form.Size            = New-Object System.Drawing.Size(640, 420)
$form.StartPosition   = "CenterScreen"
$form.FormBorderStyle = "FixedDialog"
$form.MaximizeBox     = $false
$form.Font            = New-Object System.Drawing.Font("Segoe UI", 9)

$lv = New-Object System.Windows.Forms.ListView
$lv.Location     = New-Object System.Drawing.Point(12, 12)
$lv.Size         = New-Object System.Drawing.Size(490, 355)
$lv.View         = [System.Windows.Forms.View]::Details
$lv.FullRowSelect = $true
$lv.GridLines     = $true
$lv.MultiSelect   = $false
[void]$lv.Columns.Add("Name", 170)
[void]$lv.Columns.Add("Path", 315)

function Refresh-List {
    $lv.Items.Clear()
    foreach ($f in $script:favList) {
        $row = New-Object System.Windows.Forms.ListViewItem($f.name)
        [void]$row.SubItems.Add($f.path)
        [void]$lv.Items.Add($row)
    }
}
Refresh-List

function Make-Button($text, $x, $y) {
    $btn = New-Object System.Windows.Forms.Button
    $btn.Location = New-Object System.Drawing.Point($x, $y)
    $btn.Size     = New-Object System.Drawing.Size(110, 30)
    $btn.Text     = $text
    return $btn
}

$btnAdd    = Make-Button "Add"       514  12
$btnRemove = Make-Button "Remove"    514  50
$btnUp     = Make-Button "Move Up"   514  100
$btnDown   = Make-Button "Move Down" 514  138
$btnSave   = Make-Button "Save"      514  335

# ---- Add ----------------------------------------------------------------
$btnAdd.Add_Click({
    $dlg = New-Object System.Windows.Forms.Form
    $dlg.Text            = "Add Favorite"
    $dlg.Size            = New-Object System.Drawing.Size(420, 190)
    $dlg.StartPosition   = "CenterParent"
    $dlg.FormBorderStyle = "FixedDialog"
    $dlg.MaximizeBox     = $false
    $dlg.Font            = New-Object System.Drawing.Font("Segoe UI", 9)

    $lblName = New-Object System.Windows.Forms.Label
    $lblName.Text     = "Display Name:"
    $lblName.Location = New-Object System.Drawing.Point(12, 15)
    $lblName.Size     = New-Object System.Drawing.Size(90, 20)

    $txtName = New-Object System.Windows.Forms.TextBox
    $txtName.Location = New-Object System.Drawing.Point(110, 12)
    $txtName.Size     = New-Object System.Drawing.Size(280, 22)

    $lblPath = New-Object System.Windows.Forms.Label
    $lblPath.Text     = "Path:"
    $lblPath.Location = New-Object System.Drawing.Point(12, 50)
    $lblPath.Size     = New-Object System.Drawing.Size(90, 20)

    $txtPath = New-Object System.Windows.Forms.TextBox
    $txtPath.Location = New-Object System.Drawing.Point(110, 47)
    $txtPath.Size     = New-Object System.Drawing.Size(220, 22)

    $btnBrowse = New-Object System.Windows.Forms.Button
    $btnBrowse.Text     = "..."
    $btnBrowse.Location = New-Object System.Drawing.Point(338, 46)
    $btnBrowse.Size     = New-Object System.Drawing.Size(52, 24)
    $btnBrowse.Add_Click({
        $fbd = New-Object System.Windows.Forms.FolderBrowserDialog
        $fbd.Description = "Select a folder"
        if ($fbd.ShowDialog() -eq "OK") {
            $txtPath.Text = $fbd.SelectedPath
            if ($txtName.Text -eq "") {
                $txtName.Text = Split-Path $fbd.SelectedPath -Leaf
            }
        }
    })

    $btnOK = New-Object System.Windows.Forms.Button
    $btnOK.Text         = "Add"
    $btnOK.Location     = New-Object System.Drawing.Point(220, 110)
    $btnOK.Size         = New-Object System.Drawing.Size(80, 28)
    $btnOK.DialogResult = "OK"
    $dlg.AcceptButton   = $btnOK

    $btnCancel = New-Object System.Windows.Forms.Button
    $btnCancel.Text         = "Cancel"
    $btnCancel.Location     = New-Object System.Drawing.Point(310, 110)
    $btnCancel.Size         = New-Object System.Drawing.Size(80, 28)
    $btnCancel.DialogResult = "Cancel"
    $dlg.CancelButton       = $btnCancel

    $dlg.Controls.AddRange(@($lblName, $txtName, $lblPath, $txtPath, $btnBrowse, $btnOK, $btnCancel))

    if ($dlg.ShowDialog() -eq "OK") {
        $n = $txtName.Text.Trim()
        $p = $txtPath.Text.Trim()
        if ($n -ne "" -and $p -ne "") {
            [void]$script:favList.Add([PSCustomObject]@{ name = $n; path = $p })
            Refresh-List
            $lv.Items[$lv.Items.Count - 1].Selected = $true
            $lv.EnsureVisible($lv.Items.Count - 1)
        }
    }
})

# ---- Remove -------------------------------------------------------------
$btnRemove.Add_Click({
    if ($lv.SelectedIndices.Count -eq 0) { return }
    $idx = $lv.SelectedIndices[0]
    $script:favList.RemoveAt($idx)
    Refresh-List
    if ($lv.Items.Count -gt 0) {
        $lv.Items[[Math]::Min($idx, $lv.Items.Count - 1)].Selected = $true
    }
})

# ---- Move Up ------------------------------------------------------------
$btnUp.Add_Click({
    if ($lv.SelectedIndices.Count -eq 0) { return }
    $idx = $lv.SelectedIndices[0]
    if ($idx -eq 0) { return }
    $tmp                        = $script:favList[$idx - 1]
    $script:favList[$idx - 1]   = $script:favList[$idx]
    $script:favList[$idx]       = $tmp
    Refresh-List
    $lv.Items[$idx - 1].Selected = $true
    $lv.EnsureVisible($idx - 1)
})

# ---- Move Down ----------------------------------------------------------
$btnDown.Add_Click({
    if ($lv.SelectedIndices.Count -eq 0) { return }
    $idx = $lv.SelectedIndices[0]
    if ($idx -ge $script:favList.Count - 1) { return }
    $tmp                        = $script:favList[$idx + 1]
    $script:favList[$idx + 1]   = $script:favList[$idx]
    $script:favList[$idx]       = $tmp
    Refresh-List
    $lv.Items[$idx + 1].Selected = $true
    $lv.EnsureVisible($idx + 1)
})

# ---- Save ---------------------------------------------------------------
$btnSave.Add_Click({
    Save-Favorites
    $form.Close()
})

$form.Controls.AddRange(@($lv, $btnAdd, $btnRemove, $btnUp, $btnDown, $btnSave))
[void]$form.ShowDialog()
