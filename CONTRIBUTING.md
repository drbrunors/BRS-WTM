# Como contribuir

Obrigado pelo interesse no BRS WTM.

Criado por Ti-BrunoSaraiva @BRSinformatica

## Preparação

- Windows 10/11, 64 bits.
- [rustup](https://rustup.rs/); a toolchain está fixada em `rust-toolchain.toml`.

```powershell
cargo build --workspace
cargo test --workspace
```

Para os sensores, instale o .NET 8 SDK ou mais recente e execute
`./scripts/build-hardware.ps1`. O script usa o lockfile NuGet versionado e
não altera a velocidade física das ventoinhas. Veja [sensores](docs/hardware.md).

### Testes

Alguns testes iniciam processos filhos de curta duração (`cmd.exe`, `ping.exe`)
e aplicam limites a eles. Eles não tocam outros processos.

## Antes de abrir um pull request

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

O CI executa as mesmas verificações e gera o MSI e o ZIP.

## Diretrizes

- Todo código `unsafe` fica em `wtm-sys`. Cada bloco `unsafe` precisa de um comentário `// SAFETY:`.
- A lógica de decisão fica em `wtm-policy` e deve permanecer pura, para poder ser testada.
- Qualquer alteração de processo passa por `wtm_core::control`, que aplica as regras de proteção e a checagem de reuso de PID.
- Comportamento novo que possa afetar processos em execução deve respeitar `dry_run`.
- Ações das ferramentas do sistema que alteram a máquina exigem administrador, confirmação e registro em `%ProgramData%\BRSWTM\logs\system-tools.log`.
- Acrescente uma entrada em **Unreleased** no `CHANGELOG.md`.

## Release

1. Atualize a versão no `Cargo.toml` da raiz, no projeto do provedor de hardware e nas entradas do workspace no `Cargo.lock`. Mova as entradas **Unreleased** para um título de versão com data.
2. Execute `scripts/ci/verify-release.ps1 -Tag v0.1.0`, substituindo a tag pretendida.
3. Rode format, Clippy, documentação e testes. Envie o commit e espere o CI antes de criar a tag.
4. Crie e envie a tag: `git tag v0.1.0` e `git push origin v0.1.0`.
5. O fluxo de release gera o ZIP portátil e o MSI, cada um com o arquivo `.sha256`.

Testes de instalador que alteram a máquina pertencem a VMs descartáveis.

A assinatura é opcional até o mantenedor configurá-la. Veja [assinatura no Windows](docs/signing.md).
