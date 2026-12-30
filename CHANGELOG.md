# Changelog

Todas as mudanças relevantes deste projeto são documentadas aqui. O formato segue
[Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o projeto usa
[Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

## [0.1.0] - 2026-12-30

Primeira versão do BRS WTM.

### Added

- Gerenciador de tarefas para Windows, com interface em português do Brasil e inglês disponível.
- Serviço `BRSWTM`, linha de comando `brs` e aplicativo `brswtm`.
- Aba **Ferramentas do Sistema** e o comando `brs tools` para estado da máquina, inventário JSON/CSV, limpeza, SFC, DISM, rede, Windows Update, spooler, ponto de restauração e `chkdsk`.
- Sensores de hardware somente para leitura.
- Instalador MSI e pacote ZIP gerados pelo GitHub Actions.

### Changed

- Identidade própria: binários `brswtm.exe`, `brs.exe` e `brswtm-service.exe`, pipe `\\.\pipe\BRSWTM` e dados em `%ProgramData%\BRSWTM`.
- Autoria: Criado por Ti-BrunoSaraiva @BRSinformatica.
