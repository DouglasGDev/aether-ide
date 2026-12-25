# Ver no celular

O celular acompanha o que você desenha: mudou no editor, mudou na mão. Não precisa instalar nada no aparelho nem compilar. Funciona pelo navegador, em Android e iPhone.

## Primeira vez

- Ligue o celular no Wi-Fi da mesma rede do computador. O computador pode estar no cabo.
- Na IDE, clique em **Celular**, na barra de cima (ou **Executar → Ver no celular (QR)…**).
- Se o Windows perguntar se o Aether pode usar a rede, clique em **Permitir**. Se a sua rede aparece como pública, marque também as redes públicas.
- Aponte a câmera do celular para o QR code e abra o endereço.

## Nas próximas vezes

Não precisa fazer nada: a IDE liga o espelho sozinha quando abre, e o endereço continua o mesmo. Deixe a página aberta no celular ou salve nos favoritos. Para ler o QR de novo, clique em **Celular**.

Fechar a janela do QR não desliga. Para desligar, use o botão **Desligar** nela.

## O que funciona no celular

- Telas, temas e estilos, como no app.
- A navegação declarada nos eventos.
- Toque, chaves, caixas, abas, controle deslizante, listas (arraste para rolar) e digitação.
- Deslizar para o lado. A pressão longa responde ao soltar, e a rolagem para onde o dedo soltou.
- Trocar de aba no editor leva o celular junto.
- As listas ligadas a dados mostram as linhas gravadas no projeto.

## O que só funciona no app (F5)

O código Rust do `handlers.rs` não roda no celular, porque precisa ser compilado. Um botão que só chama uma função sua mostra no celular o aviso de que ela só roda no app. Banco de dados e internet também ficam de fora. Para testar isso, use **F5**.

O espelho não é um APK. Para instalar o app no Android, com o seu código, use **Gerar APK (Android)**.

## Não conectou?

- Confira se o celular está na mesma rede, e não nos dados móveis nem numa rede de visitantes.
- Desligue a VPN no computador e no celular, ou permita nela o acesso à rede local.
- Se o computador tem mais de uma rede, o botão **Outro endereço** mostra o próximo QR.
- Se você usa um antivírus com firewall próprio, libere o `aether-ide`.

## Segurança

Enquanto o espelho está ligado, quem estiver na mesma rede **e tiver o endereço** vê as telas e toca nelas. O endereço leva uma chave sorteada, mas a conexão não é criptografada. Use numa rede sua e desligue em rede pública.
