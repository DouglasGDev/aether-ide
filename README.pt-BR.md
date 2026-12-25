# Aether

**IDE visual feita em Rust: desenhe a tela, escreva só a lógica e rode nativo, sem WebView.**

🇺🇸 [Read in English](README.md) · [Página do projeto](https://douglasgdev.github.io/aether-ide/)

![A IDE do Aether: paleta e estrutura à esquerda, a tela no centro e a aba Eventos à direita](docs/assets/ide-designer.png)

Arraste componentes para a tela, ajuste as propriedades e dê duplo clique para escrever o evento em Rust. O Aether gera o projeto; o `handlers.rs` é seu e nunca é sobrescrito.

## Experimente

Você precisa de um Rust atual ([rustup.rs](https://rustup.rs)) e, no Windows, das ferramentas de compilação C++ do Visual Studio.

```sh
git clone https://github.com/DouglasGDev/aether-ide
cd aether-ide
cargo run --locked -p aether-ide
```

A IDE abre num **projeto de teste**: uma cópia de [`examples/vitrine`](examples/vitrine) guardada em `workspace/`, para você mexer à vontade. Abra o código, troque o valor de `VENDA` em `registrar_venda_on_click`, aperte **F5** e clique no botão. A primeira compilação leva alguns minutos.

<p>
<img src="docs/assets/vitrine-inicio.jpg" width="240" alt="Tela inicial com cartões de vendas e três botões">
<img src="docs/assets/vitrine-painel.jpg" width="240" alt="Painel com abas e barras de progresso">
<img src="docs/assets/vitrine-ajustes.jpg" width="240" alt="Ajustes com interruptor, controle deslizante e campo de texto">
</p>

## Destaques

- **Desenho nativo:** wgpu, layout com Taffy e texto com glyphon. O app é um binário comum.
- **Seu código continua seu:** a lógica mora no `handlers.rs`; o resto é regerado.
- **Ver no celular:** leia um QR code e a tela muda enquanto você edita (desenho e navegação; o seu código Rust roda no app compilado).
- **APK para Android pela IDE:** primeira versão, com chave de teste, só 64 bits, ainda sem fontes de banco ou internet.
- **Recursos do celular no seu código Rust:** câmera, galeria, localização (pedindo a permissão), vibração, compartilhar e links.
- **Dados ligados à tela:** CSV, SQLite, ODBC (Windows) e REST.
- **Validação sem abrir o app:** `F6` ou `--validar` clicam cada ação desenhada.
- **Estilo sem CSS:** classes como `bg-primary rounded-lg p-4` e temas prontos.
- **Acessibilidade:** leitor de tela pelo AccessKit, com ordem do Tab.

## Situação

O desktop funciona, o Android está na primeira versão e o iOS está planejado. O Aether é novo: espere arestas e conte o que encontrar.

## Documentação

- [Guia completo](docs/guia.md)
- [Ajuda por assunto](docs/ajuda/) (também dentro da IDE: aperte F1)
- [Plano das fases](docs/RPA-IDE-Visual-Mobile-Rust.md)

## Como contribuir

Issues e pull requests são bem-vindos. Veja [CONTRIBUTING.md](CONTRIBUTING.md).

## Licença

[Apache 2.0](LICENSE-APACHE) ou [MIT](LICENSE-MIT), à sua escolha.
