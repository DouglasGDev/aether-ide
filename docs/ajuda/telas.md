# Telas e componentes

## Montar a tela

- **Arraste** da paleta para a tela. Soltar dentro de um Container põe o componente dentro dele.
- **Ctrl+clique** marca mais de um. As setas movem, Shift+setas mudam o tamanho.
- A árvore **Estrutura**, embaixo da paleta, mostra quem está dentro de quem.
- No inspetor, a aba **Propriedades** muda texto, nome, tamanho e posição; **Estilo** muda cores e letras.

## O nome do componente

O nome é como o `Name` do Delphi: único na tela e usado no código, entre aspas. Renomeie antes de escrever o código, ou troque o nome também dentro das funções.

## Várias telas

Use o **+** ao lado das abas ou **Projeto → Nova tela**. A tela inicial é a que abre quando o app roda, e se escolhe no mesmo menu.

Para mudar de tela sem escrever código, abra a aba **Eventos** e use **ir para…**. No código, use `app.push("NomeDaTela")` para abrir e `app.back()` para voltar.

## Cada componente

O tópico **Componentes e seus eventos** lista todos, com o que cada um dispara e o código que costuma ser usado com ele.
