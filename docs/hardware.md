# Sensores

O BRS WTM mostra temperaturas, rotação de ventoinha, potência, tensão, carga e clocks somente quando o provedor os informa. Valores desconhecidos ficam indisponíveis. A leitura é somente leitura: esta versão não altera a velocidade das ventoinhas.

## Preparação

Os pacotes ZIP e MSI incluem `hardware/brswtm-hardware.exe` e os avisos de licença. O auxiliar é autocontido. Em um checkout de desenvolvimento:

```powershell
cargo build --workspace
./scripts/build-hardware.ps1
target/debug/brs.exe sensors --json
```

A compilação do provedor precisa do .NET 8 SDK ou mais recente. Ela restaura o lockfile versionado e fixa o LibreHardwareMonitorLib 0.9.6. Para uma compilação de release, use `-OutputDir target/release/hardware` depois de `cargo build --release --workspace`.

O auxiliar é encontrado ao lado do executável; builds de depuração também procuram em `target/debug/hardware`. Não há busca no PATH nem comando de provedor arbitrário. Quando o auxiliar está ausente, o `System32/nvidia-smi.exe` do driver NVIDIA instalado fornece telemetria de GPU somente leitura, se disponível.

O script usa `win-x64` por padrão e executa o autoteste do auxiliar publicado. No Windows ARM64, compile para o diretório `hardware` ao lado do aplicativo ARM64.

No Snapdragon, o LibreHardwareMonitor 0.9.6 falha na detecção de CPU. O auxiliar ARM64 pula essa sonda, ativa sensores de bateria e memória e lê contadores de desempenho do Windows.

**Zonas térmicas (ACPI)** usa os nomes de zona do firmware. Uma zona como `\_SB.TZ0` não estabelece qual componente ela mede. O auxiliar deixa essas temperaturas separadas das leituras de CPU e ignora zonas inativas.

A interface lê dados em cache do serviço, ou inicia um worker somente leitura no modo local. A linha de comando lê localmente. A descoberta ocorre cerca de a cada dois segundos. Amostras com mais de dez segundos são marcadas como desatualizadas. Um erro de coleta limpa imediatamente as leituras em cache.

No x64, a biblioteca LibreHardwareMonitor fixada usa PawnIO para recursos de CPU e placa-mãe que precisam de acesso ao kernel. O ZIP e o MSI do BRS WTM enviam o auxiliar em modo usuário e os avisos da biblioteca. Sensores que dependem de PawnIO precisam de um driver PawnIO compatível já instalado, de um chip suportado e de acesso de administrador. Sem o driver, a biblioteca lê zeros, então temperatura, potência, tensão e clock da CPU são relatados como indisponíveis, e o aviso do sensor cita o PawnIO (instale em [pawnio.eu](https://pawnio.eu) ou com `winget install namazso.PawnIO`).

[Mudança de driver no upstream](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/pull/1857) ·
[Fonte PawnIO fixada](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/blob/3d331e3370efb858411f19511373eff65a218701/LibreHardwareMonitorLib/PawnIo/PawnIo.cs)

## Validação

As verificações automáticas cobrem valores finitos, atualidade e correlação de respostas do protocolo. Elas não estabelecem o comportamento térmico de um modelo específico de hardware.

Referências: [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor).
