# Aether IDE

IDE visual estilo Delphi para desenvolvimento mobile nativo em Rust puro.

## Arquitetura

```
crates/
  aether-core/        # Design Model, Property System, IR
  aether-designer/    # Form Designer (egui-based canvas)
  aether-inspector/   # Object Inspector (property editor)
  aether-codegen/     # Code Generator (IR → Rust)
  aether-runtime/     # Runtime library (imported by generated apps)
  aether-widgets/     # Widget library (shared designer/runtime)
  aether-ide/         # IDE binary (composes everything)
```

## Workflow

Ver `AGENTS.md` para regras de branch, commit e merge.

## Plano

Ver `docs/RPA-IDE-Visual-Mobile-Rust.md` para o plano completo.
