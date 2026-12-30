<p align="center">
  <img src="assets/logo.svg" width="112" height="112" alt="BRS WTM">
</p>

<h1 align="center">BRS WTM</h1>

<p align="center"><b>Gerenciador de tarefas e ferramentas de suporte para PCs Windows de loja.</b></p>

BRS WTM é um gerenciador de tarefas e ferramentas de suporte para PCs Windows, criado por Ti-BrunoSaraiva @BRSinformatica para cerca de 21 lojas (cerca de 63 PCs).

O código permanece sob a licença MIT. Consulte [LICENSE](LICENSE).

A interface padrão é o português do Brasil. O inglês continua disponível.

## O que o programa faz

- Lista processos, serviços, inicialização, portas, discos e desempenho, no estilo de um gerenciador de tarefas.
- Mantém o serviço `BRSWTM`, com a identidade BRS WTM.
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

Ações que alteram o sistema pedem confirmação, exigem administrador e são registradas em `%ProgramData%\BRSWTM\logs\system-tools.log`.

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

Esses nomes usam a identidade BRS WTM (`BRS WTM`, `%ProgramData%\BRSWTM`).

## Instalar no Windows

Windows 10 1809 ou posterior, ou Windows 11, 64 bits.

- **MSI**: instala o aplicativo e o serviço. Pede aprovação de administrador.
- **ZIP**: extraia e abra `brswtm.exe`.

```powershell
brs list --sort mem -n 20
brs tools status
brs tools inventory --json
brs tools clean
brs tools sfc --yes
```

O serviço lê `%ProgramData%\BRSWTM\config.toml`.

## Gerar o instalador no Windows

Pré-requisitos: Rust (a versão está em `rust-toolchain.toml`), .NET 8 SDK e o WiX indicado em `dotnet-tools.json`.

```powershell
cargo build --locked --release --workspace
.\scripts\build-hardware.ps1 -OutputDir target\release\hardware
dotnet tool restore
dotnet wix extension add WixToolset.Util.wixext/5.0.2
$version = "0.1.0"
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

O CI em `.github/workflows/ci.yml` repete a compilação, o MSI e o ZIP em `windows-latest`.

## Desenvolvimento

```powershell
cargo build --locked --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Arquitetura

| Crate | Função |
|---|---|
| `wtm-sys` | Wrappers Win32 e NT; único crate com `unsafe` |
| `wtm-core` | Amostragem, inventário e ferramentas de sistema |
| `wtm-policy` | Regras, limites e configuração |
| `wtm-ipc` | Protocolo do pipe local |
| `wtm-service` | Serviço Windows, histórico e pedidos privilegiados |
| `wtm-gui` | Aplicativo egui (`brswtm.exe`) |
| `wtm-cli` | Linha de comando (`brs.exe`) |

## Licença

[MIT](LICENSE). Copyright (c) 2026 Ti-BrunoSaraiva @BRSinformatica.

Criado por Ti-BrunoSaraiva @BRSinformatica.
