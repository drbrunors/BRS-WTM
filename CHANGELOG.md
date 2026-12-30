# Changelog

Todas as mudanças relevantes deste projeto são documentadas aqui. O formato segue
[Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o projeto usa
[Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

## [0.1.0] - 2026-12-30

Primeira versão do BRS WTM.

BRS WTM é um gerenciador de tarefas e um conjunto de ferramentas de suporte para PCs Windows. A janela mostra processos, serviços, desempenho e sensores. A linha de comando `brs` consulta o sistema e executa as ações de suporte. O serviço `BRSWTM` aplica limites e guarda o histórico.

Requisitos: Windows 10 1809 ou posterior, ou Windows 11, 64 bits.

Instalação: o MSI `BRSWTM-0.1.0-x64.msi` instala o aplicativo e o serviço. O ZIP `brswtm-x86_64-pc-windows-msvc.zip` é a versão portátil. O ZIP `brswtm-aarch64-pc-windows-msvc.zip` atende Windows ARM64. Cada arquivo tem um `.sha256`.

Esta versão não está assinada. O Windows SmartScreen pode avisar que o editor é desconhecido.

Criado por Ti-BrunoSaraiva @BRSinformatica

### Added

- Gerenciador de tarefas para Windows, com interface em português do Brasil e inglês disponível.
- Serviço `BRSWTM`, linha de comando `brs` e aplicativo `brswtm`.
- Aba **Ferramentas do Sistema** e o comando `brs tools` para estado da máquina, inventário JSON/CSV, limpeza, SFC, DISM, rede, Windows Update, spooler, ponto de restauração e `chkdsk`.
- Sensores de hardware somente para leitura.
- Ícone próprio do BRS WTM, com monitor, gráfico e monograma, nos executáveis, na janela, na bandeja, no instalador e no README.
- Instalador MSI e pacotes ZIP x64 e ARM64 gerados pelo GitHub Actions, cada um com SHA-256.

### Changed

- Identidade própria: binários `brswtm.exe`, `brs.exe` e `brswtm-service.exe`, pipe `\\.\pipe\BRSWTM` e dados em `%ProgramData%\BRSWTM`.
- Autoria: Criado por Ti-BrunoSaraiva @BRSinformatica.

### Fixed

- Letras B, R e S do ícone, com o mesmo peso, para o monograma ler BRS com clareza.
- A janela `brswtm.exe` não fecha mais ao abrir: a checagem de atualização usava um endereço vazio, e o WinHTTP lia fora do buffer. Falha de rede ou de HTTP só registra o erro. A checagem consulta as releases de `drbrunors/BRS-WTM`.
