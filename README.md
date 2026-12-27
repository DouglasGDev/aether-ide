# Aether

<p align="center">
<a href="https://douglasgdev.github.io/aether-ide/"><img src="docs/assets/capa.jpg" width="100%" alt="Aether: design the screen, write only the logic. Three phones showing the Aurora Café demo app"></a>
</p>

<p align="center">
<a href="https://github.com/DouglasGDev/aether-ide/releases/latest"><img src="docs/assets/botao-baixar.svg" height="44" alt="Download for Windows"></a>
<a href="https://douglasgdev.github.io/aether-ide/"><img src="docs/assets/botao-site.svg" height="44" alt="Project page"></a>
<a href="docs/plano.md"><img src="docs/assets/botao-plano.svg" height="44" alt="Done and next"></a>
</p>

<p align="center">🇧🇷 <a href="README.pt-BR.md">Leia em português</a></p>

Drag components onto a canvas, set their properties and double-click a button to write what it does, in Rust. Aether generates the project and runs it natively. Your logic lives in `handlers.rs`, which is never overwritten.

## Aurora Café, a template you can download

A coffee shop app made entirely in Aether: four screens, tabs, swipe gestures, camera, location and sharing. Take it, change the texts, menu, colors and icon, and make it yours.

<p align="center">
<a href="docs/modelos/aurora-cafe.zip?raw=true"><img src="docs/assets/botao-modelo.svg" height="44" alt="Download the template"></a>
</p>

<p align="center">
<img src="docs/assets/cafe-inicio.jpg" width="24%" alt="Home screen with the coffee of the day and a loyalty card">
<img src="docs/assets/cafe-cardapio.jpg" width="24%" alt="Menu with tabs for coffees, food and order">
<img src="docs/assets/cafe-pedido.jpg" width="24%" alt="Order tab with items, total and name field">
<img src="docs/assets/cafe-loja.jpg" width="24%" alt="Shop screen with photo and location buttons">
</p>

1. Download and extract the template.
2. Drag `cafe.aetherproj` onto `aether-ide.exe` ([get the IDE](https://github.com/DouglasGDev/aether-ide/releases/latest)).
3. Press **F5** to run it on the computer, or choose **Executar → Gerar APK (Android)** to take it to your phone.

The `LEIA-ME.txt` inside (in Portuguese, [also here](examples/cafe/README.md)) says what to change first. Working from the source code, run `cargo run --locked -p aether-ide -- examples/cafe/cafe.aetherproj`.

## The screen on the canvas

![The Aether IDE with the Aurora Café home screen: component palette and tree on the left, properties on the right](docs/assets/ide-cafe.png)

## The logic in Rust

This is the stamp button of the loyalty card: read a value, change the screen, vibrate the phone.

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

## What you get

| | |
|---|---|
| **Design**<br>Drag and drop, anchors, flex layout, tabs, several screens, themes and dark mode. | **Code**<br>Rust events in a file that is yours, libraries from crates.io, help inside the IDE (F1). |
| **Phone**<br>Live preview by QR code, APK from the IDE, gestures, camera, gallery and location. | **Data**<br>CSV, SQLite, ODBC (Windows) and REST bound to the components. |
| **Native**<br>wgpu, Taffy layout and glyphon text. No WebView and no CSS. | **Quality**<br>`F6` clicks every action without opening the app; screen reader support through AccessKit. |
| **Assistant**<br>`aether-ide --mcp` lets an AI assistant design the same screens you have open. | |

## Get started

You need a recent [Rust](https://rustup.rs) and, on Windows, the Visual Studio C++ build tools. Then either [download the Windows package](https://github.com/DouglasGDev/aether-ide/releases/latest) or run it from the source:

```sh
cargo run --locked -p aether-ide
```

The IDE opens a **test project**, a copy kept aside so you can change anything. Open the code, edit `VENDA` in `registrar_venda_on_click`, press **F5** and click the button. The first build takes a few minutes. The preview by QR code shows design and navigation; your Rust code runs in the built app.

## Status

Desktop works, Android is in its first version and iOS is planned. The APK is signed with a test key, runs on 64-bit phones and does not include database or network sources yet. Aether is young: expect rough edges and please report them.

The IDE interface, the documentation and the source identifiers are in **Portuguese**. Developed and tested on Windows.

## Documentation

- [Done and next](docs/plano.md)
- [Full guide](docs/guia.md)
- [Help topics](docs/ajuda/) (also inside the IDE: press F1)

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
