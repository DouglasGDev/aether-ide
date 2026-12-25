# Aether

**A visual IDE written in Rust: design the screen, write only the logic, run native. No WebView.**

🇧🇷 [Leia em português](README.pt-BR.md) · [Project page](https://douglasgdev.github.io/aether-ide/)

![The Aether IDE: palette and tree on the left, the screen in the middle and the Events tab on the right](docs/assets/ide-designer.png)

Drag components onto a canvas, set their properties, double-click to write the event in Rust. Aether generates the project; `handlers.rs` is yours and is never overwritten.

## Try it

You need a recent [Rust](https://rustup.rs) and, on Windows, the Visual Studio C++ build tools.

```sh
git clone https://github.com/DouglasGDev/aether-ide
cd aether-ide
cargo run --locked -p aether-ide
```

The IDE opens a **test project**: a copy of [`examples/vitrine`](examples/vitrine) kept in `workspace/`, so you can change anything. Open the code, edit `VENDA` in `registrar_venda_on_click`, press **F5** and click the button. The first build takes a few minutes.

<p>
<img src="docs/assets/vitrine-inicio.jpg" width="240" alt="Home screen with sales cards and three buttons">
<img src="docs/assets/vitrine-painel.jpg" width="240" alt="Dashboard with tabs and progress bars">
<img src="docs/assets/vitrine-ajustes.jpg" width="240" alt="Settings with a switch, a slider and a text field">
</p>

## Highlights

- **Native rendering:** wgpu, Taffy layout and glyphon text. The app is a regular binary.
- **Your code stays yours:** logic lives in `handlers.rs`; the rest is regenerated.
- **Live preview on your phone:** scan a QR code and watch the screen change while you edit (design and navigation; your Rust code runs in the built app).
- **Android APK from the IDE:** first version, signed with a test key, 64-bit only, no database or network sources yet.
- **Phone features from your Rust code:** camera, gallery, location (asking for permission), vibration, share and links.
- **Data binding:** CSV, SQLite, ODBC (Windows) and REST.
- **Headless validation:** `F6` or `--validar` clicks every action without opening the app.
- **Styling without CSS:** utility classes such as `bg-primary rounded-lg p-4`, plus ready-made themes.
- **Accessibility:** screen reader support through AccessKit, tab order included.

## Status

Desktop works, Android is in its first version, iOS is planned. Aether is young: expect rough edges and please report them.

The IDE interface, the documentation and the source identifiers are in **Portuguese**. Developed and tested on Windows.

## Documentation

- [Full guide](docs/guia.md)
- [Help topics](docs/ajuda/) (also inside the IDE: press F1)
- [Roadmap](docs/RPA-IDE-Visual-Mobile-Rust.md)

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
