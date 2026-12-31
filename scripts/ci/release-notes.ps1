param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$Root = (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent),
    [string]$OutFile = ''
)
$ErrorActionPreference = 'Stop'
$version = $Tag.TrimStart('v')
$changelog = Get-Content (Join-Path $Root 'CHANGELOG.md') -Raw
$entry = [regex]::Match($changelog, "(?ms)^## \[$([regex]::Escape($version))\] - [0-9]{4}-[0-9]{2}-[0-9]{2}\r?\n(.*?)(?=^## \[|\z)")
if (-not $entry.Success -or -not $entry.Groups[1].Value.Trim()) {
    throw "Missing dated changelog entry for $Tag."
}

$notes = @"
# BRS WTM $version

BRS WTM é um gerenciador de tarefas e um conjunto de ferramentas de suporte para PCs Windows.

Criado por Ti-BrunoSaraiva @BRSinformatica

## O que é

A janela ``brswtm.exe`` mostra processos, serviços, desempenho e sensores. A linha de comando ``brs.exe`` faz as mesmas consultas e as ações de suporte. O serviço ``BRSWTM`` aplica limites e guarda o histórico.

## Recursos

- Lista de processos, serviços, inicialização, portas, discos e desempenho.
- Sensores de hardware somente para leitura.
- Interface em português do Brasil, com inglês disponível.
- Aba **Ferramentas do Sistema** e o comando ``brs tools``.

## Ferramentas do sistema

Estado da máquina, inventário JSON/CSV, limpeza de temporários, SFC, DISM, DNS, renovação de IP, redefinição de rede, reparo do Windows Update, spooler, ponto de restauração e ``chkdsk``. Ações que alteram o sistema pedem administrador, confirmação e ficam registradas em ``%ProgramData%\BRSWTM\logs\system-tools.log``.

## Requisitos

Windows 10 1809 ou posterior, ou Windows 11, 64 bits.

## Como instalar

- **MSI** ``BRSWTM-$version-x64.msi``: instala o aplicativo e o serviço em ``Program Files\BRS WTM``. O Windows pede aprovação de administrador.
- **ZIP** ``brswtm-$version-x86_64-pc-windows-msvc.zip``: extraia e abra ``brswtm.exe``.
- **ZIP ARM64** ``brswtm-$version-aarch64-pc-windows-msvc.zip``: extraia e abra ``brswtm.exe``.

Confira cada arquivo com o ``.sha256`` publicado ao lado.

## SmartScreen

Esta versão não está assinada. O Windows SmartScreen pode avisar que o editor é desconhecido. Baixe os arquivos deste release, confira o SHA-256 e só então abra o instalador ou o ZIP.

## Alterações

$($entry.Groups[1].Value.Trim())
"@

if ($OutFile) {
    Set-Content -LiteralPath $OutFile -Value $notes -Encoding utf8
} else {
    Write-Output $notes
}
