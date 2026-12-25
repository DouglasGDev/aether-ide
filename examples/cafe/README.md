# Aurora Café: um modelo para o seu app

Um app de loja com quatro telas, abas, gestos, câmera e localização, feito no Aether.
Copie, troque o que quiser e use como o seu.

## Abrir

1. Extraia esta pasta para onde quiser. O que você mudar fica nela.
2. Arraste o arquivo `cafe.aetherproj` para cima do `aether-ide.exe`.
3. Aperte **F5** para rodar no computador. A primeira vez demora alguns minutos.

Ainda não tem o Aether?
[Baixe aqui](https://github.com/DouglasGDev/aether-ide/releases/latest).

No celular: botão **Celular** para ver o desenho ao vivo, ou
**Executar → Gerar APK (Android)** para instalar o app com o seu código.

## O que mudar primeiro

- **Textos e preços:** clique no texto na tela e mude a propriedade **text**.
- **Cardápio:** mude a lista na tela (propriedade **items**) e a tabela `CAFES` ou `COMIDAS`
  no começo do código (tecla **F12**), na mesma ordem. Os preços estão em centavos.
- **Nome da loja:** o título da tela Início, o texto da tela Sobre e `LOJA` no código.
- **Cores:** **Projeto → Temas e aparência** muda todas as telas de uma vez.
- **Ícone:** **Projeto → Ícone do app**.

## Nome do app no celular

É a linha `name:` de `cafe.aetherproj`. Ao trocar, renomeie também a pasta do app para o nome
novo em minúsculas, sem acentos, com `_` nos espaços e `_app` no fim.
Exemplo: `Padaria Sol` usa a pasta `padaria_sol_app`. É lá que fica o seu código.

A loja, o endereço e os preços são de exemplo.
