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
| `ui.separator()` dentro de `ui.horizontal` | a régua pede a altura *disponível*: a janela cresce um tique por quadro até sair da tela | `rail` + `rail_line` |
| `ScrollArea::vertical().auto_shrink([false, false])` | o espaço reservado vira buraco quando a lista está no começo | `auto_shrink([false, true])` + `max_height` |
| `max_height(ui.available_height())` dentro de container que mede o conteúdo | o teto vira escada: cada quadro pede mais caixa que o anterior (`579,1 → 607,7` px) e a janela sai da tela | `max_height(constante)` + `id_salt` próprio |
| Grade com célula de largura mínima fixa e sem rolo | dezoito colunas a 56 px esticam a janela para 1529 px | `ScrollArea::horizontal()` em volta do cabeçalho **e** das linhas |
| Número com cota conhecida em `TextEdit` | o autor digita `300000` e o campo engole | `DragValue` com `range`, `speed`, `suffix` e a cota no hover |
| Lista de painel feita de `selectable_label` com a contagem no hover | o dado só aparece se o autor desconfia dele | `line_row` / `item` |
| Célula de grade com a largura do próprio texto | uma coluna comprida empurra as vizinhas para fora | `cell` / `cell_editor` na largura combinada |
| Fala do componente decidida onde ele é pintado | a prancheta diz uma coisa e o app fala outra | `aether-core::acessibilidade` é o dono; quem pinta só traduz |
| Ordem do Tab contada por quem percorre o teclado | a prancheta numera uma casa e o app visita outra | `layout.tab_order` no documento, `ordem_por_tab_order` como único dono |
| Painel de teste que passa do `screen_rect` | o `Area` sobe entre quadros e o retângulo lido no quadro anterior já era | viewport de teste com altura de sobra e leitura sempre depois da pintura |
| Recusa de escrita marcada só no aperto | o autor já fechou o painel quando descobre que a operação estava torta | `DataSource::validate` lê a operação no manifesto; o aperto só confirma o que a validação deixou passar |
| Endereço com o ambiente dentro na prévia | o token do acesso entra na tela, no log e no histórico do IDE | `aether-data::prever` devolve o endereço como o autor o escreveu, com `%VAR%` por expandir |
| Botão de escrita ligado por decisão do painel | o autor aperta numa origem que o conector não escreve e descobre no erro, depois de fechar o painel | o `ligado` e a dica desligada saem da mesma conta que `gravar_na_origem` despacha (`Conector::analisar` + a regra de tabela inteira) |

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

Um painel de lista + inspetor (o jeito que o Fontes de dados ficou) faz assim:

```rust
let topo = ui.cursor().min.y;
let mut vão = 0.0;
ui.horizontal_top(|ui| {
    ui.vertical(|ui| {
        ui.set_width(216.0);
        panel::section(ui, "fontes do projeto", Some("de onde vêm as colunas"));
        panel::item(ui, nome, &detalhe, escolhida); // uma linha por fonte
    });
    vão = panel::rail(ui);
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        panel::panel_header(ui, nome, |ui| { /* chips + renomear + excluir */ });
        panel::item(ui, coluna, tipo, marcada == Some(i));
        panel::cell(ui, "id", largura, true); // grade no prumo
        panel::cell_editor(ui, &mut texto, largura);
    });
});
panel::rail_line(ui, vão, topo, ui.cursor().min.y);
```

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
| `LINE_H` | a altura de uma linha de lista ou de grade | 22 px |
| `line_row(ui, escolhida, conteúdo)` | a linha clicável de uma lista, largura do painel | LINE_H + 2 |
| `item(ui, nome, detalhe, escolhido)` | linha de identificador: nome à esquerda, o resto na ponta, cortado no que coube | LINE_H |
| `cell(ui, texto, largura, cabeçalho)` | célula de grade que não empurra a coluna | LINE_H |
| `cell_editor(ui, texto, largura)` | a mesma célula digitável, no prumo das outras | LINE_H |
| `rail(ui)` → `rail_line(ui, x, de, até)` | o vão entre as metades de um painel e a régua dele | traço 1 px |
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
pílulas, a linha de lista quadrada e a grade no prumo). Interação se testa batendo no
widget de verdade — ver os cliques reais em
[`panels/data.rs`](../crates/aether-ide/src/panels/data.rs) e em
[`inspector.rs`](../crates/aether-inspector/src/inspector.rs), que usam
`Event::PointerMoved`/`PointerButton` num `egui::Context` headless. Não vale
reimplementar o layout no teste para afirmar algo sobre ele.

Geometria de janela se mede no que foi pintado: `FullOutput.shapes` traz as caixas, e
`Shape::visual_bounding_rect()` dá o retângulo de cada uma. É assim que
`o_painel_nao_cresce_nem_vaza_da_janela`
([`panels/data.rs`](../crates/aether-ide/src/panels/data.rs)) roda seis quadros do
painel headless e exige que a Window não mude de tamanho entre eles e que nada pinte
por fora dela — a sombra da janela fica de fora da conta porque é desenhada fora de
propósito. Contagem de linha se lê do **texto pintado** (`Text::visual_bounding_rect()`),
não das caixas: um retângulo de `Shape::Rect` com `blur_width > 0` é a sombra, e ela fica
de fora da medida de propósito.

## Suspensa que escolhe

Duas superfícies pedem uma lista nascida embaixo de um campo: o autocomplete de
**classes** na aba Estilo e a busca de **coluna** num `ComboBox` ligado
([`inspector.rs`](../crates/aether-ide/src/inspector.rs)). O egui não faz isso sozinho
e as três regras abaixo vêm de defeito observado, não de gosto:

- `popup_below_widget` devolve `None` para quem não abriu a suspensa. A lista precisa
  de `memory.open_popup(id)` no mesmo quadro em que é montada e de `close_popup()` no
  escolha — e `close_popup` só quando **a sua** está aberta (`is_popup_open(id)`),
  senão ela fecha a suspensa de outro widget.
- Com `PopupCloseBehavior::CloseOnClick` a lista morre no quadro do **aperto**, então o
  escolha nunca existe. Use `IgnoreClicks` e feche você mesmo depois de escolher.
- No quadro do aperto o egui já devolve o foco do campo. Quem monta a lista a partir de
  `response.has_focus()` vê a lista esvaziar justo na hora de escolher — a lista vive
  enquanto a suspensa está aberta, e o escolha pega em
  `is_pointer_button_down_on()`, não em `clicked()`.

Os testes `a_busca_de_coluna_filtra_e_escolhe` e
`o_autocompletar_de_classe_surge_na_tela_e_escolhe` batem assim de verdade (mover →
apertar → soltar) e ainda exigem um quadro parado depois: uma `Area` nova gasta o
primeiro quadro medindo a si mesma, e a janela parada é o estado que o autor vê.
