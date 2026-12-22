# Sistema visual do IDE

A interface do Aether é uma ferramenta, não uma página. O objetivo é o autor achar
o controle em um relance e ler a explicação **depois** que pedir. Todo painel, janela
e diálogo do IDE segue as mesmas peças, definidas em
[`crates/aether-widgets/src/panel.rs`](../crates/aether-widgets/src/panel.rs).

## A regra que organiza a casa

> **Uma peça diz cada coisa, e a explicação só aparece quando pedem.**

Daí as proibições, todas nascidas de tela poluída que já existiu:

| Não se faz | Porque | Use |
|---|---|---|
| Título de painel com `label(strong)` solto | cada janela inventava um cabeçalho | [`panel_header`](../crates/aether-widgets/src/panel.rs) |
| Contagem ou estado em texto corrido ("existem 4 fontes…") | o número se perde no parágrafo | `chip` + `plural` |
| Legenda permanente embaixo de um controle | o usuário lê uma vez e paga o espaço para sempre | `info` (selo com hover) ou a `hint` de `group`/`section` |
| Separador + rótulo solto agrupando campos | não agrupa nada visualmente | `group` + `card` |
| `ui.horizontal` com dois `label` fingindo formulário | desalinha e não declara o campo | `row` (editável) / `key_value` (leitura) |
| Frase de "nada aqui" embaixo do conteúdo | o conteúdo não existe nesse caso | `empty_state` **no lugar** do conteúdo |
| Comando da barra de ferramentas repetido no rodapé da janela | duas âncoras para a mesma ação | rodapé só com o que é daquela janela |
| Altura fixa de painel (`exact_height`) | corta conteúdo ou abre buraco | deixe a carcaça medir o conteúdo |
| Tom inventado na hora (`Color32::from_rgb` local) | o mesmo aviso sai de cor diferente em cada painel | `Tone::{Neutral,Accent,Warn,Bad}::cor()` |

## Anatomia de uma superfície

```rust
panel::panel_header(ui, &nome, |ui| {
    panel::chip(ui, &panel::plural(n, "fonte", "fontes"), Tone::Neutral);
    panel::chip(ui, "1 ligação quebrada", Tone::Bad);
    panel::info(ui, "o que este painel faz e onde o resultado aparece");
});
panel::group(ui, "Nova fonte", Some("a sintaxe do conector mora aqui"), |ui| {
    panel::row(ui, "Nome", 160.0, |ui| ui.text_edit_singleline(&mut nome));
});
panel::footer(ui, |ui| {
    ui.button("Desfazer o último gesto"); // o primeiro item vira a ponta direita
});
```

Ordem fixa: **cabeçalho → grupos → estado vazio → rodapé**. A ação principal do rodapé
é a primeira declarada, porque o layout é `right_to_left`.

## Peças

| Peça | Papel | Medida |
|---|---|---|
| `panel_header(ui, título, trailing)` | único título de painel; contagens e ações à direita | 13,5 pt strong |
| `chip(ui, texto, tom)` | contagem ou estado | 18 px de altura, raio 9 |
| `info(ui, texto)` | documentação revelada no hover | selo de 14 px |
| `section(ui, título, hint)` | rótulo de seção do inspetor (caixa alta, uma linha) | 11 pt strong + selo |
| `group(ui, rótulo, hint, conteúdo)` | agrupamento com campos dentro | respiro 10/4 |
| `card(ui, conteúdo)` | a caixa do grupo | fundo 249/251/252, borda, margem 8×7 |
| `row(ui, rótulo, largura, controle)` | linha editável, rótulo declara o campo | 26 px |
| `key_value(ui, chave, valor)` | leitura rotulada, valor monoespaçado | 11,5 pt |
| `empty_state(ui, frase)` | a única frase de "nada aqui" | 11,5 pt MUTED |
| `tool_group(ui, conteúdo)` | caixa de comandos afins na barra de ferramentas | raio 7 |
| `footer(ui, ações)` | barra de ações da janela | separador + direita→esquerda |
| `plural(n, um, vários)` / `compacta(texto, n)` | português da contagem e corte com `…` | — |

## Cor e legibilidade

- Tokens de UI em [`ui.rs`](../crates/aether-widgets/src/ui.rs): `SURFACE`, `CANVAS`,
  `BORDER`, `MUTED`, `TEXT`, `ACCENT`, `SELECTED`, mais `WARN`/`BAD` do `Tone`.
- `Neutral` é contexto, `Accent` é ação, `Warn`/`Bad` é o que impede o app de gerar.
- A régua de contraste é a mesma do auditor (`minimo_legivel` em
  [`auditoria.rs`](../crates/aether-core/src/auditoria.rs)): 4,5:1 abaixo de 24 px,
  3:1 a partir de 24 px. O teste `todo_tom_de_chip_se_le_sobre_o_proprio_fundo`
  garante que nenhuma pílula do vocabulário fica ilegível.

## Onde mora o desenho

- `crates/aether-ide/src/main.rs` — o documento e a mecânica do projeto (telas,
  salvar/abrir, gerar, rodar, clipboard, undo). O `update()` é só a tabela do que
  desenhar, em ordem: menu → barra → estado → colunas → prancheta → janelas.
- `crates/aether-ide/src/panels/<superfície>.rs` — um módulo por superfície
  (`chrome`, `code`, `data`, `dialogs`, `navigation`, `screens`, `structure`,
  `styles`, `theme`, `validation`). Cada um é um `impl AetherIde` que só cuida da
  própria janela; o estado continua na struct raiz.
- `crates/aether-inspector/src/inspector.rs` — as abas do inspetor usam as mesmas
  peças (`section`, `row`, `key_value`, `chip`, `empty_state`).
- `crates/aether-widgets/src/panel.rs` — o vocabulário. Peça nova só entra aqui,
  com teste de madeira junto.

## Teste de madeira

O vocabulário tem teste próprio em `panel.rs`: as medidas que a convenção promete
(uma linha de seção, selo de 14 px, campo que não estoura a linha, contraste das
pílulas). Interação se testa batendo no widget de verdade — ver os cliques reais em
[`panels/structure.rs`](../crates/aether-ide/src/panels/structure.rs), que usam
`Event::PointerMoved`/`PointerButton` num `egui::Context` headless. Não vale
reimplementar o layout no teste para afirmar algo sobre ele.
