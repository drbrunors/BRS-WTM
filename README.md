<p align="center">
  <img src="assets/logo.svg" width="112" height="112" alt="BRS WTM">
</p>

<p align="center">
  <img src="assets/brswtm-256.png" width="128" height="128" alt="Ícone do BRS WTM">
</p>

<h1 align="center">BRS WTM</h1>

<p align="center"><b>Gerenciador de tarefas e ferramentas de suporte para PCs Windows de loja.</b></p>

BRS WTM acompanha processos, serviços, desempenho e hardware, e reúne ações de suporte usadas no dia a dia de cerca de 21 lojas (cerca de 63 PCs Windows).

A interface padrão é o português do Brasil. O inglês continua disponível.

Criado por Ti-BrunoSaraiva @BRSinformatica

## Baixar

[![Baixar o BRS WTM](https://img.shields.io/github/v/release/drbrunors/BRS-WTM?label=Baixar&style=for-the-badge)](https://github.com/drbrunors/BRS-WTM/releases/latest)

**[Baixar a versão mais recente](https://github.com/drbrunors/BRS-WTM/releases/latest)**

- Instalador (recomendado): `BRSWTM-<versão>-x64.msi`
- Portátil: `brswtm-<versão>-x86_64-pc-windows-msvc.zip`

Confira o SHA-256 do instalador antes de abrir:

```powershell
Get-FileHash .\BRSWTM-*.msi -Algorithm SHA256
```

Compare o hash com o arquivo `.sha256` publicado ao lado do instalador.

## Recursos

- Lista processos, serviços, inicialização, portas, discos e desempenho, no estilo de um gerenciador de tarefas.
- Mantém o serviço `BRSWTM` para limites, regras e histórico.
- Mostra sensores somente para leitura.
- Na aba **Ferramentas do Sistema**, e no comando `brs tools`, oferece ações de suporte:
  - estado da máquina: nome, Windows, compilação, tempo ligado, último boot e ativação
  - inventário exportável em JSON ou CSV (CPU, RAM, discos e saúde SMART, rede e programas instalados)
  - limpeza de arquivos temporários
  - SFC `/scannow` e DISM `RestoreHealth`, com progresso
  - limpeza de DNS, renovação de IP e redefinição de Winsock/TCP-IP
  - reparo do Windows Update
  - reinício do spooler e limpeza da fila de impressão
  - ponto de restauração
  - verificação de disco (`chkdsk`)
  - relatório de saúde com nota, checklist de proteção, teste de rede, relógio, impressoras, relatório da visita e inventário em uma linha
  - registro de auditoria (`brs tools log`) e alertas de disco, SMART e temperatura

Ações que alteram o sistema pedem confirmação, exigem administrador e são registradas em `%ProgramData%\BRSWTM\logs\system-tools.log`.

Não há capturas de tela neste repositório.

## Requisitos

- Windows 10 1809 ou posterior, ou Windows 11, 64 bits.
- Para compilar: Rust (a versão está em `rust-toolchain.toml`), .NET 8 SDK e o WiX indicado em `dotnet-tools.json`.

## Instalação

### MSI

O instalador `BRSWTM-<versão>-x64.msi` coloca o aplicativo e o serviço em `Program Files\BRS WTM`, adiciona `brs` ao PATH e cria o atalho no menu Iniciar. O Windows pede aprovação de administrador. Baixe-o em [releases/latest](https://github.com/drbrunors/BRS-WTM/releases/latest).

### ZIP

Extraia o arquivo `brswtm-<versão>-x86_64-pc-windows-msvc.zip` e abra `brswtm.exe`. No Windows ARM64, use `brswtm-<versão>-aarch64-pc-windows-msvc.zip`. O serviço pode ser instalado depois com `brswtm-service.exe install`, em uma pasta que só administradores possam alterar.

## Uso da interface

Abra **BRS WTM** no menu Iniciar. A janela mostra visão geral, processos, desempenho, sensores e as ferramentas do sistema. Clique com o botão direito em um processo para as ações. O selo no canto superior indica se a janela está ligada ao serviço; execute como administrador para enviar comandos pelo serviço.

A aba **Sobre** mostra a versão e a autoria.

## Uso da linha de comando `brs`

```powershell
brs list --sort mem -n 20
brs top
brs info chrome
brs sensors --json
brs tools status
brs tools inventory --json
brs tools inventory --csv
brs tools clean
brs tools sfc --yes
```

`brs tools` sem argumentos lista os subcomandos. Ações que alteram o sistema pedem `--yes` e administrador.

## Ferramentas do sistema

| Comando | Função |
|---|---|
| `brs tools status` | Nome, Windows, tempo ligado e ativação |
| `brs tools inventory` | Inventário de hardware, discos, rede e programas |
| `brs tools clean` | Varredura de temporários; `--apply` limpa |
| `brs tools flush-dns` | Limpa o cache DNS |
| `brs tools renew-ip` | Libera e renova o DHCP |
| `brs tools net-reset` | Limpa DNS e redefine Winsock/TCP-IP |
| `brs tools sfc` | Executa `sfc /scannow` |
| `brs tools dism` | Executa DISM RestoreHealth |
| `brs tools wu-repair` | Repara o Windows Update |
| `brs tools spooler` | Reinicia o spooler; `--clear` limpa a fila |
| `brs tools restore-point` | Cria um ponto de restauração |
| `brs tools chkdsk C:` | Verifica um volume; `--fix --reboot-ok` agenda `chkdsk /F` |
| `brs tools health` | Relatório de saúde com nota de 0 a 100 |
| `brs tools protection` | Checklist de proteção |
| `brs tools net-test` | Ping, DNS e hosts extras |
| `brs tools clock` | Hora, fuso e sincronização (`--sync --yes`) |
| `brs tools printers` | Impressoras, página de teste e porta 9100 |
| `brs tools visit-report` | Relatório da visita em Documentos\BRS WTM\visitas |
| `brs tools inventory --csv --append arquivo.csv` | Uma linha por PC, com BOM UTF-8 e `;` |
| `brs tools log` | Registro de auditoria; `--json` e `--since` |

As mesmas ações estão na aba **Ferramentas do Sistema**.

## Identidade nesta máquina

| Item | Nome |
|---|---|
| Janela | `brswtm.exe` |
| Linha de comando | `brs.exe` |
| Serviço | `brswtm-service.exe`, nome no SCM `BRSWTM` |
| Sensor | `hardware\brswtm-hardware.exe` |
| Pipe | `\\.\pipe\BRSWTM` |
| Dados | `%ProgramData%\BRSWTM` |
| Registro | `Software\BRSWTM` |
| Instalação | `BRS WTM` |

O serviço lê `%ProgramData%\BRSWTM\config.toml`.

## Como compilar

No Windows, com os pré-requisitos instalados:

```powershell
cargo build --locked --release --workspace
.\scripts\build-hardware.ps1 -OutputDir target\release\hardware
dotnet tool restore
dotnet wix extension add WixToolset.Util.wixext/5.0.2
$version = "0.2.0"
dotnet wix build installer\BRSWTM.wxs -ext WixToolset.Util.wixext -arch x64 -d Version=$version -d BinDir=target\release -o dist\BRSWTM-$version-x64.msi
```

Para o ZIP portátil:

```powershell
New-Item -ItemType Directory -Path dist\brswtm -Force | Out-Null
Copy-Item target\release\brswtm.exe, target\release\brs.exe, target\release\brswtm-service.exe dist\brswtm
Copy-Item target\release\hardware dist\brswtm -Recurse
Copy-Item README.md, LICENSE, CHANGELOG.md dist\brswtm
Compress-Archive -Path dist\brswtm\* -DestinationPath dist\brswtm-x86_64-pc-windows-msvc.zip -Force
```

O CI em `.github/workflows/ci.yml` repete a compilação, o MSI e o ZIP em `windows-latest`. O fluxo de release em `.github/workflows/release.yml` publica os mesmos artefatos quando uma tag `v*` é enviada.

## Desenvolvimento

```powershell
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Estrutura dos crates

| Crate | Função |
|---|---|
| `wtm-sys` | Wrappers Win32 e NT; único crate com `unsafe` |
| `wtm-core` | Amostragem, inventário e ferramentas de sistema |
| `wtm-policy` | Regras, limites e configuração |
| `wtm-ipc` | Protocolo do pipe local |
| `wtm-service` | Serviço Windows, histórico e pedidos privilegiados |
| `wtm-gui` | Aplicativo egui (`brswtm.exe`) |
| `wtm-cli` | Linha de comando (`brs.exe`) |

Os nomes internos dos crates permanecem `wtm-*`. Os binários, o serviço e os dados usam a identidade BRS WTM.

## Licença e autor

[MIT](LICENSE).

Criado por Ti-BrunoSaraiva @BRSinformatica
