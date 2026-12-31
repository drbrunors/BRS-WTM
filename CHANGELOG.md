# Changelog

Todas as mudanças relevantes deste projeto são documentadas aqui. O formato segue
[Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e o projeto usa
[Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Fixed

- O CI volta a executar formatação, Clippy e testes mesmo quando o ciclo de vida do instalador falha, e passa a instalar o MSI gerado no próprio job.
- A publicação do release usa o repositório atual e envia os arquivos quando a tag já existe, sem alterar as notas.
- O README aponta para o release mais recente, e os ZIP publicados passam a incluir a versão no nome.

## [0.2.0] - 2026-12-31

Versão de suporte de loja do BRS WTM. A aba **Kit de ferramentas** permanece como estava.

### Added

- Relatório de saúde com nota de 0 a 100, checklist de proteção, teste de rede, relógio, diagnóstico de impressoras, relatório da visita e inventário em uma linha por PC.
- Registro de auditoria com data ISO, usuário, máquina, ação, argumentos, resultado, código de saída e duração, com rotação de 5 MiB em cinco gerações.
- Alertas de pouco espaço em disco, falha preditiva SMART e temperatura alta, com limites em `config.toml`.
- Tema escuro **BRS petróleo**, accent verde-água e marca completa na barra lateral e na bandeja.
- Modo suporte de loja, ligado por padrão em instalação nova, que recolhe as páginas de ajuste fino em **Avançado**.

### Changed

- A identidade visual passa a usar a paleta do ícone. O Sobre e as boas-vindas mostram o ícone e o texto de suporte às lojas.
- Os grupos da navegação passam a MONITORAMENTO, EQUIPAMENTOS, PROTEÇÃO, SISTEMA e BRS WTM.
- Textos em português evitam calques como Regulador, orçamento de recursos e Deadlock.

### Fixed

- Testes que ainda citavam `WTM.exe` ou `BRS WTM.EXE`.
- A resposta Recent do pipe passa a codificar o mesmo tipo da variante pública.
- Os testes do motor usam um pipe exclusivo, mesmo com o serviço BRSWTM instalado.
- Sobras de Telegram e de provedor de IA nos testes visuais e no pacote de suporte.

## [0.1.1] - 2026-12-30

Versão de correção do BRS WTM. A aba **Kit de ferramentas** permanece como estava.

### Changed

- Textos visíveis passam a citar `brswtm-service` no lugar de `wtm-service` (instalação, console e mensagens). Os nomes internos dos crates não mudam.
- O reparo do Windows Update aborta se algum `net stop` falhar, reinicia o que parou, usa pastas de backup com data e hora e restaura as pastas se a reinicialização dos serviços falhar depois de renomear.
- A limpeza da fila de impressão não apaga `System32\spool\PRINTERS` se o spooler não parar, e tenta iniciá-lo de novo em caso de erro. A interface e o `brs tools spooler` separam **só reiniciar o spooler** de **limpar a fila**.
- O log das ferramentas do sistema só grava em `%ProgramData%\BRSWTM` se essa pasta (ou `logs`) já existir e for gravável; senão usa `%LOCALAPPDATA%\BRSWTM\logs`. A pasta em ProgramData não é criada por essa rotina.
- `sfc`, DISM, `net`, `chkdsk`, PowerShell, `cmd`, `netsh`, `ipconfig` e ferramentas semelhantes são resolvidos pelo diretório do sistema, não pelo PATH.
- As confirmações da aba **Ferramentas do Sistema** e de `brs tools` descrevem o efeito real: redefinição de rede (queda, IP estático, reinício e cópia da configuração atual), `chkdsk /F` no volume do sistema (reinício e confirmação extra; no CLI, `--fix --reboot-ok`). Falha parcial devolve erro.
- O pipe IPC encerra clientes silenciosos: prazo para o Hello e tempo ocioso nas leituras seguintes, liberando o limite de 16 clientes.
- SFC e DISM decodificam UTF-16LE, OEM e UTF-8, leem stderr, têm tempo limite e cancelamento; a aba mostra progresso e a saída.
- O atualizador aceita só HTTPS nos metadados e no instalador e recusa redirecionamento para HTTP. Enquanto a compilação não estiver assinada, a instalação exige confirmação explícita com o SHA-256.
- Na limpeza, só arquivos temporários (com idade mínima) vêm ligados por padrão. Caches de navegador, shaders e logs CBS/DISM/Windows Update ficam disponíveis para marcar.
- O perfil padrão de loja/PDV mantém `dry_run = true`, desliga `game_mode` e `rescue_core`, e documenta que as Ferramentas do Sistema não dependem de dry-run.
- Tradução para pt-BR de cabeçalhos e avisos do Defender que ainda estavam em inglês.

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
