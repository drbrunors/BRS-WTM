# Política de segurança

O serviço do BRS WTM roda como LocalSystem e pode alterar ou encerrar processos.
Relatos de segurança são tratados com prioridade.

Criado por Ti-BrunoSaraiva @BRSinformatica

## Como relatar uma vulnerabilidade

Não abra uma issue pública. Envie o relato de forma privada ao mantenedor,
Ti-BrunoSaraiva @BRSinformatica, pelo canal privado do repositório quando ele
estiver publicado. Inclua os passos para reproduzir e a versão afetada.

## Versões suportadas

Somente a versão mais recente recebe correções.

## Notas de desenho

- Pedidos de controle pelo pipe nomeado são aceitos apenas de administradores elevados. Usuários interativos podem consultar o estado básico.
- Consultas de detalhe de processo são executadas com a identidade do cliente.
- O pipe recusa clientes remotos, é criado com `FILE_FLAG_FIRST_PIPE_INSTANCE` e os clientes verificam que o servidor é o serviço `BRSWTM` instalado.
- O diretório de dados (`%ProgramData%\BRSWTM`, com `config.toml` e o histórico de uso) só pode ser escrito por SYSTEM e Administradores.
- Processos centrais do Windows, processos críticos e o próprio BRS WTM nunca podem ser limitados, suspensos ou encerrados.
- A aplicação automática começa em modo de simulação, e o Memory Guard precisa de um aceite separado.
- As ferramentas do sistema que alteram a máquina exigem administrador, confirmação e registro em `%ProgramData%\BRSWTM\logs\system-tools.log`.

## Ferramentas de segurança do Windows

A substituição do Gerenciador de Tarefas e o bloqueio de executáveis gravam registros explícitos em Image File Execution Options (IFEO). O bloqueio por firewall cria regras nomeadas no Firewall do Windows. Dumps completos de processo são um diagnóstico pedido pelo usuário e podem conter segredos. Essas operações podem ser visíveis a produtos de segurança. [Integração com o Gerenciador de Tarefas](docs/task-manager.md)

Em caso de falso positivo, registre a versão, o SHA-256 do artefato, o nome da detecção e a ação do usuário que a antecedeu. Mantenha as proteções normais do Windows e envie o artefato verificado pelo canal do fabricante. [Instalar e verificar](docs/installation.md) · [Envio de arquivo à Microsoft](https://www.microsoft.com/en-us/wdsi/filesubmission)

## Compatibilidade do serviço

A interface e o serviço negociam um protocolo IPC exato antes de processar pedidos. Atualize a interface, a linha de comando e o serviço juntos. Depois de uma mudança de protocolo, uma interface incompatível pode rodar localmente, mas as operações do serviço exigem uma instalação correspondente.

Ao alterar um pedido, uma resposta ou um tipo aninhado do IPC, revise a codificação postcard e a ordem dos enums. Preserve o layout de bytes quando possível e incremente o protocolo em mudanças incompatíveis. Documente a atualização no changelog. [Instalação e atualização](docs/installation.md)

O [escopo da revisão de segurança](docs/security-review-scope.md) identifica as fronteiras de confiança e os alvos de verificação de uma revisão do código.
