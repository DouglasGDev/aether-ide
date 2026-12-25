# Gerar APK (Android)

O APK é o arquivo de instalação do Android. Aqui o app vira um programa de verdade no celular, com o código do seu `handlers.rs`, sem precisar do computador para rodar. Para só conferir o desenho, sem compilar, use **Ver no celular**.

## O que o computador precisa

- O **Android Studio**, com o **NDK** instalado: SDK Manager → SDK Tools → NDK.
- O alvo Android do Rust, uma vez só. Num terminal: `rustup target add aarch64-linux-android`

## Gerar o arquivo

**Executar → Gerar APK (Android)**. O andamento aparece na **Saída**. A primeira vez demora alguns minutos; as próximas são rápidas. No fim, o botão **Abrir a pasta do APK** mostra o arquivo, dentro de `apk` na pasta do app gerado.

Você pode copiar o arquivo para o celular e tocar nele. O Android vai pedir para permitir a instalação de fontes desconhecidas.

## Ícone do app

**Projeto → Ícone do app…** mostra como o ícone vai aparecer. Sem escolher nada, o app leva a inicial do nome sobre a cor principal do tema.

- **Escolher imagem…** copia um PNG para a pasta do projeto, como `icone.png`. Prefira um quadrado de 512 × 512 ou maior.
- Uma imagem que preenche o quadrado todo ocupa o ícone inteiro. As bordas podem ser arredondadas pelo aparelho, então deixe o que importa mais perto do meio.
- Um desenho com fundo transparente entra menor, sobre fundo branco; se o desenho for claro, sobre fundo escuro.
- **Voltar ao padrão** não apaga a sua imagem: ela fica como `icone-anterior.png`.

O ícone muda no próximo **Gerar APK**.

## Instalar pelo cabo

- No celular: **Configurações → Sobre o telefone**, toque sete vezes em **Número da versão**.
- Em **Opções do desenvolvedor**, ligue a **Depuração USB**.
- Ligue o cabo e toque em **Permitir** no aviso que aparece no aparelho.
- Na IDE: **Executar → Instalar no celular (USB)**. O app é instalado e abre sozinho.

Pela linha de comando é o mesmo: `aether-ide --apk projeto.aetherproj` ou `aether-ide --instalar projeto.aetherproj`.

## Como o app se comporta no celular

- A tela desenhada é ampliada até caber na largura do aparelho. Componentes com âncora acompanham o espaço que sobra.
- Toque é o clique. Segurar um botão que tem **Pressão longa** responde sem soltar.
- Arrastar rola as listas, e um arremesso continua rolando até perder a força. Tocar segura a rolagem sem apertar nada.
- Deslizar para o lado troca de aba e dispara os eventos de deslizar. O gesto que começa na borda do aparelho é do Android (voltar).
- O botão **Voltar** do Android volta à tela anterior e, na primeira, fecha o app.
- O teclado aparece ao tocar num campo.

## Limites desta versão

- Só aparelhos de 64 bits, com Android 8 ou mais novo.
- O APK leva a **chave de teste**: serve para instalar no seu aparelho e mostrar para outras pessoas, não para publicar na Play Store.
- Fontes de dados ligadas a banco ou internet ainda não vão para o Android.
- O teclado pode não entregar letras com acento, e pode cobrir o campo que está no fim da tela.
- Copiar e colar não funciona no celular.
- **iPhone:** não dá para gerar no Windows; a Apple exige um Mac.
