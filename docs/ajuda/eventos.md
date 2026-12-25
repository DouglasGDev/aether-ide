# Eventos e código

## Dar uma ação a um componente

- Selecione o componente e abra a aba **Eventos** no inspetor.
- Aperte **Criar** ao lado do evento, por exemplo **Clique**. O código abre já dentro da função.
- Ou dê um **duplo clique** no componente, na tela.

Na mesma linha dá para escolher uma função que já existe, digitar outro nome e apertar Enter, ou escolher **(nenhuma)** para desligar o evento.

Só o evento que você atribuiu ganha função. Componente sem ação não faz nada quando clicado.

## Gestos de toque

Além do **Clique** e da **Mudança**, a aba **Eventos** oferece:

- **Pressão longa** (botões): dispara com o dedo ainda em cima, depois de meio segundo, no lugar do clique.
- **Deslizar ← esquerda** e **Deslizar direita →**: num componente ou na tela inteira. Para pegar a tela inteira, selecione a própria tela.

Quem responde ao deslizar é o componente mais de cima, sob o dedo, que tenha o evento. Uma **Página de abas** já troca de aba sozinha; na primeira e na última, o gesto passa para quem está atrás. Por isso **Deslizar direita →** com **ir para… voltar** na tela funciona também onde há abas.

No PC, com o mouse, não há deslizar: teste no celular ou no espelho.

## Na tela de código

- **F12** vai e volta entre o desenho e o código.
- À esquerda fica a lista de funções: clique para ir até ela.
- Em **Inserir no código**, escolha um componente e clique no que quer fazer com ele. A linha entra onde está o cursor.
- **Ctrl+S** salva, **F5** compila e roda.

## A forma de uma função de evento

Toda função de evento recebe o `app`, que é por onde se mexe na tela.

```rust
pub fn entrar_on_click(app: &mut App) {
    let senha = app.text("Senha").unwrap_or_default().to_string();
    if senha.is_empty() {
        app.message("Digite a senha.");
        return;
    }
    app.push("Principal");
}
```

## Sem escrever código

Na aba **Eventos**, **ir para…** muda de tela e **dados…** anda ou grava numa fonte de dados. Os dois podem ser usados junto com uma função sua: ela roda primeiro.

## Se não compilar

A **Saída** abre com os erros no topo, e o editor vai para a linha do primeiro erro. Corrija e aperte F5 de novo.
