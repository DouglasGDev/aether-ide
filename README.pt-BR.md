# Aether

<p align="center">
<a href="https://douglasgdev.github.io/aether-ide/"><img src="docs/assets/capa.pt-BR.jpg" width="100%" alt="Aether: desenhe a tela, escreva só a lógica. Três celulares com o app de demonstração Aurora Café"></a>
</p>

<p align="center">
<a href="https://github.com/DouglasGDev/aether-ide/releases/latest"><img src="docs/assets/botao-baixar.pt-BR.svg" height="44" alt="Baixar para Windows"></a>
<a href="https://douglasgdev.github.io/aether-ide/"><img src="docs/assets/botao-site.pt-BR.svg" height="44" alt="Página do projeto"></a>
<a href="docs/plano.md"><img src="docs/assets/botao-plano.pt-BR.svg" height="44" alt="Feito e o que falta"></a>
</p>

<p align="center">🇺🇸 <a href="README.md">Read in English</a></p>

Arraste componentes para a tela, ajuste as propriedades e dê duplo clique num botão para escrever, em Rust, o que ele faz. O Aether gera o projeto e roda nativo. A sua lógica mora no `handlers.rs`, que nunca é sobrescrito.

## Aurora Café, um modelo para baixar

Um app de cafeteria feito inteiro no Aether: quatro telas, abas, gestos, câmera, localização e compartilhamento. Pegue, troque textos, cardápio, cores e ícone, e faça o seu.

<p align="center">
<a href="docs/modelos/aurora-cafe.zip?raw=true"><img src="docs/assets/botao-modelo.pt-BR.svg" height="44" alt="Baixar o modelo"></a>
</p>

<p align="center">
<img src="docs/assets/cafe-inicio.jpg" width="24%" alt="Tela inicial com o café do dia e o cartão fidelidade">
<img src="docs/assets/cafe-cardapio.jpg" width="24%" alt="Cardápio com as abas de cafés, comidas e pedido">
<img src="docs/assets/cafe-pedido.jpg" width="24%" alt="Aba do pedido com itens, total e nome">
<img src="docs/assets/cafe-loja.jpg" width="24%" alt="Tela da loja com botões de foto e localização">
</p>

1. Baixe e extraia o modelo.
2. Arraste o `cafe.aetherproj` para cima do `aether-ide.exe` ([baixe a IDE](https://github.com/DouglasGDev/aether-ide/releases/latest)).
3. Aperte **F5** para rodar no computador, ou escolha **Executar → Gerar APK (Android)** para levar ao celular.

O `LEIA-ME.txt` que vai dentro ([também aqui](examples/cafe/README.md)) diz o que mudar primeiro. A partir do código-fonte, use `cargo run --locked -p aether-ide -- examples/cafe/cafe.aetherproj`.

## A tela na prancheta

![A IDE do Aether com a tela inicial do Aurora Café: paleta e estrutura à esquerda, propriedades à direita](docs/assets/ide-cafe.png)

## A lógica em Rust

Este é o botão de carimbar o cartão fidelidade: lê um valor, muda a tela e vibra o celular.

```rust
/// chamado por: Inicio · Carimbar [onClick]
pub fn carimbar_on_click(app: &mut App) {
    let atual = app.value("Progresso").unwrap_or(0.0) as u32;
    let carimbos = if atual >= 10 { 1 } else { atual + 1 };
    app.set_value("Progresso", f64::from(carimbos));
    app.set_text("Carimbos", &format!("{carimbos} de 10 cafés para ganhar um"));
    app.vibrar(40);
}
```

## O que vem junto

| | |
|---|---|
| **Desenhar**<br>Arrastar e soltar, âncoras, layout flexível, abas, várias telas, temas e modo escuro. | **Programar**<br>Eventos em Rust num arquivo que é seu, bibliotecas do crates.io, ajuda dentro da IDE (F1). |
| **Celular**<br>Prévia ao vivo por QR code, APK pela IDE, gestos, câmera, galeria e localização. | **Dados**<br>CSV, SQLite, ODBC (Windows) e REST ligados aos componentes. |
| **Nativo**<br>wgpu, layout com Taffy e texto com glyphon. Sem WebView e sem CSS. | **Qualidade**<br>`F6` clica cada ação sem abrir o app; leitor de tela pelo AccessKit. |
| **Assistente**<br>`aether-ide --mcp` deixa um assistente de IA desenhar nas mesmas telas que você tem abertas. | |

## Como começar

Você precisa de um Rust atual ([rustup.rs](https://rustup.rs)) e, no Windows, das ferramentas de compilação C++ do Visual Studio. Depois, [baixe o pacote para Windows](https://github.com/DouglasGDev/aether-ide/releases/latest) ou rode a partir do código:

```sh
cargo run --locked -p aether-ide
```

A IDE abre num **projeto de teste**, uma cópia separada em que dá para mexer à vontade. Abra o código, troque o valor de `VENDA` em `registrar_venda_on_click`, aperte **F5** e clique no botão. A primeira compilação leva alguns minutos. A prévia por QR code mostra desenho e navegação; o seu código Rust roda no app compilado.

## Situação

O desktop funciona, o Android está na primeira versão e o iOS está planejado. O APK usa chave de teste, roda em celulares de 64 bits e ainda não leva fontes de banco ou internet. O Aether é novo: espere arestas e conte o que encontrar.

## Documentação

- [Feito e o que falta](docs/plano.md)
- [Guia completo](docs/guia.md)
- [Ajuda por assunto](docs/ajuda/) (também dentro da IDE: aperte F1)

## Como contribuir

Issues e pull requests são bem-vindos. Veja [CONTRIBUTING.md](CONTRIBUTING.md).

## Licença

[Apache 2.0](LICENSE-APACHE) ou [MIT](LICENSE-MIT), à sua escolha.
