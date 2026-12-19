# AGENTS.md — Regras de Workflow para Agentes

## Regras Obrigatórias

### Branches
- **Nunca trabalhe direto na `main`.** Crie uma branch por tarefa/feature.
- Nome da branch: `fase/N-breve-descricao` (ex: `fase/1-design-model`, `fase/2-codegen-basico`).
- Uma branch por fase do plano. Múltiplos commits dentro da mesma branch são OK.

### Workflow
1. Crie a branch a partir de `main`.
2. Implemente a tarefa na branch.
3. **Teste tudo** antes de fazer merge:
   - `cargo check --workspace` — compila sem erros
   - `cargo test --workspace` — todos os testes passam (quando houver)
   - `cargo clippy --workspace` — sem warnings (quando aplicável)
   - Se a feature tem UI: rode o binário e valide visualmente
4. Se tudo passou: `commit` → `push` da branch → `merge` para `main` via PR ou fast-forward.
5. Se algo falhou: **corrija antes de fazer merge.** Nunca mande código quebrado para `main`.

### Commits
- Mensagens em português, concisas e descritivas.
- Formato: `tipo: descrição` (ex: `feat: design model com serialização RON`, `fix: corrige layout do container`).
- Tipos: `feat`, `fix`, `refactor`, `docs`, `test`, `chore`.
- Commits atômicos — uma mudança lógica por commit.

### Push
- Push a branch de trabalho após cada conjunto de commits coerente.
- Push da `main` após merge.
- Sempre push antes de reportar tarefa como concluída.

### Merge para main
- Só depois de testado e validado.
- Prefira fast-forward merge quando possível (branch limpa, sem conflitos).
- Se houver conflitos, resolva na branch, não na main.

### Testes
- Cada crate deve ter testes unitários para lógica de negócio.
- Testes de integração quando houver interação entre crates.
- Rode `cargo test --workspace` antes de TODO merge.

### Documentação
- Atualize o README se a mudança afetar a estrutura do projeto.
- Comente código apenas quando o PORQUÊ não for óbvio.
- O plano completo está em `docs/RPA-IDE-Visual-Mobile-Rust.md`.

## Estrutura do Projeto

```
aether-ide/
├── crates/
│   ├── aether-core/        # Design Model, Property System, IR, Events, Layout types
│   ├── aether-designer/    # Form Designer (canvas egui, drag-drop, selection)
│   ├── aether-inspector/   # Object Inspector (property editor)
│   ├── aether-codegen/     # Code Generator (IR → Rust source)
│   ├── aether-runtime/     # Runtime library (layout, render, events, platform)
│   ├── aether-widgets/     # Widget definitions (shared designer/runtime)
│   └── aether-ide/         # IDE binary (compõe tudo)
├── templates/              # Templates para apps gerados
├── examples/               # Exemplos de design
├── docs/                   # Documentação e plano
├── AGENTS.md               # Este arquivo
└── Cargo.toml              # Workspace root
```

## Fases do Plano

| Fase | Branch | Descrição | Status |
|------|--------|-----------|--------|
| 1 | `fase/1-design-model` | Design Model + Designer mínimo | em andamento |
| 2 | `fase/2-codegen` | Code Generator | pendente |
| 3 | `fase/3-runtime-desktop` | Runtime desktop (Taffy + wgpu) | pendente |
| 4 | `fase/4-android` | Runtime Android | pendente |
| 5 | `fase/5-ios` | Runtime iOS | pendente |
| 6 | `fase/6-widgets` | Widgets avançados + polish | pendente |

## Checklist Antes do Merge

- [ ] `cargo check --workspace` passou
- [ ] `cargo test --workspace` passou
- [ ] `cargo clippy --workspace` sem warnings novos
- [ ] Feature testada manualmente (se aplicável)
- [ ] Commits com mensagens claras
- [ ] Push da branch feito
- [ ] Merge para `main` realizado
- [ ] Push da `main` feito
