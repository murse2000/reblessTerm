$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $root "bin\Debug\reblessTerm.exe"
$asm = [Reflection.Assembly]::LoadFrom($exe)

function Invoke-Static($typeName, $methodName, [object[]]$methodArgs) {
    $type = $asm.GetType($typeName, $true)
    $method = $type.GetMethod($methodName, [Reflection.BindingFlags]"Static,Public,NonPublic")
    if ($methodArgs.Count -eq 1 -and $methodArgs[0] -is [object[]]) {
        $methodArgs = [object[]]$methodArgs[0]
    }
    if ($method.GetParameters().Count -ne $methodArgs.Count) {
        throw "$typeName.$methodName expects $($method.GetParameters().Count), got $($methodArgs.Count): $($methodArgs -join ',')"
    }
    return $method.Invoke($null, [Reflection.BindingFlags]::Default, $null, $methodArgs, [Globalization.CultureInfo]::InvariantCulture)
}

function Assert-Equal($name, $actual, $expected) {
    if ($actual -ne $expected) {
        throw "$name failed. Expected '$expected', actual '$actual'"
    }
    Write-Host "PASS $name"
}

function Assert-Throws($name, [scriptblock]$script, $expectedMessage) {
    try {
        & $script
    }
    catch {
        if ($_.Exception.Message -notlike "*$expectedMessage*") {
            throw "$name failed. Expected message containing '$expectedMessage', actual '$($_.Exception.Message)'"
        }
        Write-Host "PASS $name"
        return
    }

    throw "$name failed. Expected exception containing '$expectedMessage'"
}

function One-Arg($value) {
    $items = New-Object object[] 1
    $items[0] = $value
    return ,$items
}

$ascii = [byte[]](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "Parse" -methodArgs ([object[]]@("ABC", "ASCII")))
$hexSpaced = [byte[]](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "Parse" -methodArgs ([object[]]@("41 42 0D 0A", "HEX")))
$hexCompact = [byte[]](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "Parse" -methodArgs ([object[]]@("41420D0A", "HEX")))
$hexComma = [byte[]](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "Parse" -methodArgs ([object[]]@("0x41,0x42,0x43", "HEX")))

Assert-Equal "ASCII parse to HEX" (Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ToHex" -methodArgs (One-Arg $ascii)) "41 42 43"
Assert-Equal "Spaced HEX parse to ASCII" (Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ToAscii" -methodArgs (One-Arg $hexSpaced)) "AB\r\n"
Assert-Equal "Compact HEX parse" (Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ToHex" -methodArgs (One-Arg $hexCompact)) "41 42 0D 0A"
Assert-Equal "0x comma HEX parse" (Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ToHex" -methodArgs (One-Arg $hexComma)) "41 42 43"

[void](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ValidateHex" -methodArgs (One-Arg "41 42 0D 0A"))
[void](Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ValidateHex" -methodArgs (One-Arg "0x41,0x42,0x43"))
Assert-Throws "Invalid HEX digit validation" { Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ValidateHex" -methodArgs (One-Arg "41 GG") } "invalid digit"
Assert-Throws "Odd compact HEX validation" { Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ValidateHex" -methodArgs (One-Arg "123") } "even number"
Assert-Throws "Long HEX byte validation" { Invoke-Static -typeName "reblessTerm.DataCodec" -methodName "ValidateHex" -methodArgs (One-Arg "001 02") } "too long"

$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$listener.Start()
$tcpPort = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
$client = [System.Net.Sockets.TcpClient]::new()
$client.Connect("127.0.0.1", $tcpPort)
$serverClient = $listener.AcceptTcpClient()
$payload = [Text.Encoding]::ASCII.GetBytes("TCP-OK")
$client.GetStream().Write($payload, 0, $payload.Length)
$buffer = New-Object byte[] 64
$read = $serverClient.GetStream().Read($buffer, 0, $buffer.Length)
Assert-Equal "TCP loopback payload" ([Text.Encoding]::ASCII.GetString($buffer, 0, $read)) "TCP-OK"
$serverClient.Close()
$client.Close()
$listener.Stop()

$udpServer = [System.Net.Sockets.UdpClient]::new(0)
$udpPort = ([System.Net.IPEndPoint]$udpServer.Client.LocalEndPoint).Port
$udpClient = [System.Net.Sockets.UdpClient]::new()
$udpBytes = [Text.Encoding]::ASCII.GetBytes("UDP-OK")
[void]$udpClient.Send($udpBytes, $udpBytes.Length, "127.0.0.1", $udpPort)
$remote = [System.Net.IPEndPoint]::new([System.Net.IPAddress]::Any, 0)
$received = $udpServer.Receive([ref]$remote)
Assert-Equal "UDP loopback payload" ([Text.Encoding]::ASCII.GetString($received)) "UDP-OK"
$udpClient.Close()
$udpServer.Close()

Write-Host "All verification checks passed."
