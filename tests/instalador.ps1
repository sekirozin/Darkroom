# Instala, abre, atualiza por cima do app aberto e desinstala, do jeito que o Launcher faz (/S).
# Muda o app instalado no usuário atual: rode só no CI ou numa máquina de teste.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'

$dir = "$env:LOCALAPPDATA\Darkroom"
$exe = "$dir\darkroom.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Assert-That([bool]$Ok, [string]$What) {
    if (-not $Ok) { throw "FALHA: $What" }
    "OK: $What"
}
function Invoke-Setup([string]$Path, [string[]]$Arguments) {
    $p = Start-Process $Path -ArgumentList $Arguments -PassThru
    if (-not $p.WaitForExit(120000)) { throw "FALHA: $Path não terminou" }
    if ($p.ExitCode -ne 0) { throw "FALHA: $Path saiu com $($p.ExitCode)" }
}
function Get-RunValue { (Get-ItemProperty $run -Name Darkroom -ErrorAction SilentlyContinue).Darkroom }

if (Test-Path $exe) { throw 'O Darkroom já está instalado aqui; o teste mexeria nele.' }

Invoke-Setup $Setup '/S'
Assert-That (Test-Path $exe) 'instalou só para o usuário'
Assert-That ([bool](Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'Darkroom.lnk')) 'criou o atalho no menu Iniciar'

$app = Start-Process $exe -PassThru
Start-Sleep 8
Assert-That (-not $app.HasExited) 'o app continua aberto'
$ids = @($app.Id) + (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)").ProcessId
"Memória parado: $([math]::Round((Get-Process -Id $ids | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)) MB em $($ids.Count) processo(s)"
Assert-That ((Get-RunValue) -eq "`"$exe`"") 'inicia com o Windows por padrão'
Assert-That (Test-Path "$env:APPDATA\com.pugotilab.darkroom") 'guarda os dados na pasta do app'

Invoke-Setup $Setup '/S'
Assert-That $app.HasExited 'a atualização fecha a versão aberta'
$app = Start-Process $exe -PassThru
Start-Sleep 5
Assert-That (-not $app.HasExited) 'abre depois de atualizar'

Stop-Process -Id $app.Id -Force
# "_?=" faz o desinstalador rodar no lugar, para dar para esperar por ele.
Invoke-Setup "$dir\uninstall.exe" '/S', "_?=$dir"
Assert-That (-not (Test-Path $exe)) 'desinstalou'
Assert-That (-not (Get-RunValue)) 'não deixa o início com o Windows para trás'
