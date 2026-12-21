$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if ($env:MP_GRAPH) { Import-Module -Name $env:MP_GRAPH } else { Import-Module Microsoft.Graph.Authentication }
$scope = if ($env:MP_MAIL -eq 'true') { 'Mail.Read' } else { 'Files.Read.All' }
$account = Get-MgContext
if (!$account -or $scope -notin $account.Scopes) {
    Connect-MgGraph -Scopes $scope -ContextScope CurrentUser -UseDeviceCode -NoWelcome | Out-Null
}
if ($env:MP_MAIL -eq 'true') {
    $uri='https://graph.microsoft.com/v1.0/me/messages/'+$env:MP_QUERY+'?$select=subject,from,body'
    $msg=Invoke-MgGraphRequest -Method GET -Uri $uri -Headers @{Prefer='outlook.body-content-type="text"'}
    $result=@{text=($msg.subject + [Environment]::NewLine + $msg.from.emailAddress.address + [Environment]::NewLine + $msg.body.content)}
} else {
    $file=Invoke-MgGraphRequest -Method GET -Uri ('https://graph.microsoft.com/v1.0/shares/'+$env:MP_QUERY+'/driveItem')
    $result=@{name=$file.name;size=$file.size}
    if ($file.file -and $file.size -le 8MB -and $file.'@microsoft.graph.downloadUrl') {
        $url=[Uri]$file.'@microsoft.graph.downloadUrl'
        if ($url.Scheme -eq 'https' -and $url.Host -match '\.(sharepoint\.com|1drv\.com|onedrive\.com|live\.com)$') {
            $client=New-Object Net.WebClient
            try { $result.data=[Convert]::ToBase64String($client.DownloadData($url)) } finally { $client.Dispose() }
        }
    }
}
ConvertTo-Json -InputObject $result -Compress
