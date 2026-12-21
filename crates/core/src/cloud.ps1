$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($env:MP_GRAPH) { Import-Module -Name $env:MP_GRAPH } else { Import-Module Microsoft.Graph.Authentication }
$mail = $env:MP_MAIL -eq 'true'
$scope = if ($mail) { 'Mail.Read' } else { 'Files.Read.All' }
$account = Get-MgContext
if (!$account -or $scope -notin $account.Scopes) {
    Connect-MgGraph -Scopes $scope -ContextScope CurrentUser -UseDeviceCode -NoWelcome | Out-Null
}
if ($mail) {
    $query = [Uri]::EscapeDataString('"' + $env:MP_QUERY.Replace('"','') + '"')
    $uri = 'https://graph.microsoft.com/v1.0/me/messages?$select=subject,webLink&$top=10&$search=' + $query
    if (!$env:MP_QUERY) { $uri='https://graph.microsoft.com/v1.0/me/messages?$select=subject,webLink&$top=10' }
    $response = Invoke-MgGraphRequest -Method GET -Uri $uri
    $rows = @($response.value | ForEach-Object { @{name=$_.subject; url=$_.webLink} })
 } elseif (!$env:MP_QUERY) {
    $response = Invoke-MgGraphRequest -Method GET -Uri 'https://graph.microsoft.com/v1.0/me/drive/root/children?$select=name,webUrl&$top=30'
    $rows = @($response.value | ForEach-Object { @{name=$_.name; url=$_.webUrl} })
} else {
    $body = @{requests=@(@{entityTypes=@('driveItem'); query=@{queryString=$env:MP_QUERY}; size=10})} | ConvertTo-Json -Depth 6
    $response = Invoke-MgGraphRequest -Method POST -Uri 'https://graph.microsoft.com/v1.0/search/query' -Body $body -ContentType 'application/json'
    $rows = @($response.value[0].hitsContainers[0].hits | ForEach-Object { @{name=$_.resource.name; url=$_.resource.webUrl} })
}
ConvertTo-Json -InputObject $rows -Compress
