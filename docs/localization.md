# Idiomas

A interface e as notificações da área de trabalho estão disponíveis em português do Brasil e em inglês. O padrão é o português do Brasil.

Escolha o idioma em **Configurações > Esta janela > Idioma**. A escolha vale no quadro seguinte e fica salva por usuário do Windows. A opção de idioma do Windows usa o idioma da interface do usuário; qualquer idioma que não seja inglês abre em português do Brasil.

O texto é desenhado com as fontes do Windows. Nenhuma fonte é empacotada.

A escolha salva fica em `HKCU\Software\BRSWTM\Language` (um enum JSON). O serviço continua gravando os eventos originais; a interface traduz os modelos conhecidos ao exibi-los. Nomes de programas, caminhos, linhas de comando, chaves de configuração, identificadores de sensores e identidades de processo nunca são traduzidos.

## Manutenção das traduções

O inglês é o texto de origem no código. `crates/wtm-gui/locales/pt-BR.json` é o catálogo em português do Brasil, embutido no executável. Rótulos simples usam `i18n::tr`, e textos com variáveis usam campos numerados com `i18n::format`.

Uma chave nova precisa entrar no catálogo `pt-BR.json`. `cargo test --workspace` verifica o catálogo, os campos numerados e as duas línguas.

O ícone do produto é gerado por `logo.rs` e versionado em `assets/brswtm.ico`, `assets/logo.svg` e nos PNGs `assets/brswtm-*.png`.
