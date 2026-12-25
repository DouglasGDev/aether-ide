//! A tela de código: o `handlers.rs` do autor e o que o gerador escreve, no lugar da
//! prancheta — o F12 do Delphi.

use crate::panels::realce::{Papel, realce};
use crate::*;
use egui::text::{CCursor, CCursorRange};
use egui::{Color32, pos2, vec2};

const LETRA: f32 = 13.5;
const RECUO: usize = 4;
const FUNDO: Color32 = Color32::from_rgb(252, 253, 253);
const MARGEM_FUNDO: Color32 = Color32::from_rgb(242, 245, 247);

impl AetherIde {
    /// O editor ocupa o centro da janela: abas dos arquivos, o texto e o rodapé.
    pub(crate) fn draw_code_view(&mut self, ui: &mut egui::Ui) {
        // Nunca um editor em branco no lugar do arquivo: um documento recém-aberto chega sem
        // buffer, e um buffer vazio viraria a base da próxima geração.
        if self.handlers_buffer.is_none() {
            self.load_handlers();
        }
        let mudou_fora = self.vigiar_handlers();
        egui::TopBottomPanel::top("code_tabs")
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show_inside(ui, |ui| self.draw_code_tabs(ui));
        if mudou_fora {
            egui::TopBottomPanel::top("code_conflict")
                .frame(
                    egui::Frame::new()
                        .fill(Tone::Warn.bg())
                        .inner_margin(egui::Margin::symmetric(12, 6)),
                )
                .show_inside(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("handlers.rs mudou fora do IDE e você tem alterações aqui.");
                        if ui.button("Carregar o do disco").clicked() {
                            self.handlers_dirty = false;
                            self.load_handlers();
                        }
                        if ui.button("Ficar com o meu").clicked() {
                            self.marcar_disco();
                        }
                    });
                });
        }
        let id_posicao = egui::Id::new("code_position");
        let posicao: Option<(usize, usize)> = ui.data(|d| d.get_temp(id_posicao));
        egui::TopBottomPanel::bottom("code_footer")
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 3)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let dica = if self.code_tab == CodeTab::Handlers {
                        "Ctrl+S salva · F5 compila e roda · F12 volta ao design"
                    } else {
                        "Arquivo gerado: mude no design ou no tema · F12 volta"
                    };
                    ui.label(RichText::new(dica).size(11.0).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some((linha, coluna)) = posicao {
                            ui.label(
                                RichText::new(format!("Ln {linha}, Col {coluna}"))
                                    .monospace()
                                    .size(11.0)
                                    .color(MUTED),
                            );
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(FUNDO))
            .show_inside(ui, |ui| {
                let nova = match self.code_tab {
                    CodeTab::Handlers => self.draw_handlers_editor(ui),
                    CodeTab::Ui | CodeTab::Theme => {
                        let fonte = if self.code_tab == CodeTab::Theme {
                            aether_codegen::theme_source(&self.doc)
                        } else {
                            let escritas = aether_codegen::funcoes_escritas(
                                self.handlers_buffer.as_deref().unwrap_or_default(),
                            );
                            aether_codegen::ui_source_com(&self.doc, &escritas)
                        };
                        let mut leitura = fonte.as_str();
                        let sal = if self.code_tab == CodeTab::Theme {
                            "theme_editor"
                        } else {
                            "ui_editor"
                        };
                        editor(ui, &mut leitura, sal, None)
                            .cursor_range
                            .map(|c| linha_e_coluna(&fonte, c.primary.ccursor.index))
                    }
                };
                ui.data_mut(|d| match nova {
                    Some(p) => d.insert_temp(id_posicao, p),
                    None => d.remove::<(usize, usize)>(id_posicao),
                });
            });
    }

    fn draw_code_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            for (aba, nome) in [
                (CodeTab::Handlers, "handlers.rs · seu código"),
                (CodeTab::Ui, "ui.rs · gerado"),
                (CodeTab::Theme, "theme.rs · gerado"),
            ] {
                if ui.selectable_label(self.code_tab == aba, nome).clicked() {
                    self.code_tab = aba;
                    if aba == CodeTab::Handlers {
                        self.load_handlers();
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Voltar ao design").on_hover_text("F12").clicked() {
                    self.code_window = false;
                }
                if self.code_tab == CodeTab::Handlers {
                    if ui
                        .add_enabled(self.handlers_dirty, egui::Button::new("Salvar"))
                        .on_hover_text("Grava o handlers.rs no projeto do app · Ctrl+S")
                        .clicked()
                    {
                        self.save_handlers();
                    }
                    if self.handlers_dirty {
                        panel::chip(ui, "alterado", Tone::Warn);
                    }
                }
            });
        });
    }

    /// Devolve a posição do cursor, para o rodapé.
    fn draw_handlers_editor(&mut self, ui: &mut egui::Ui) -> Option<(usize, usize)> {
        let mut texto = self.handlers_buffer.clone().unwrap_or_default();
        let nome = self.jump_fn.take();
        let linha = self.jump_linha.take();
        let alvo = linha_alvo(&texto, nome.as_deref(), linha);
        let (enter, tab) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Tab) && !i.modifiers.shift,
            )
        });
        let pendente = self.cursor_pendente.take();
        let saida = editor(ui, &mut texto, "handlers_editor", alvo);
        let mut cursor = saida.cursor_range.map(|c| c.primary.ccursor.index);
        if let Some(posicao) = pendente {
            let mut estado = saida.state.clone();
            estado
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(posicao))));
            estado.store(ui.ctx(), saida.response.id);
            saida.response.request_focus();
            cursor = Some(posicao);
            ui.ctx().request_repaint();
        }
        if saida.response.changed() {
            let ajuste = cursor.and_then(|c| {
                if enter {
                    recuo_apos_enter(&texto, c)
                } else if tab {
                    tab_vira_espacos(&texto, c)
                } else {
                    None
                }
            });
            if let Some((novo, posicao)) = ajuste {
                texto = novo;
                cursor = Some(posicao);
                let mut estado = saida.state.clone();
                estado
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(posicao))));
                estado.store(ui.ctx(), saida.response.id);
                ui.ctx().request_repaint();
            }
            self.handlers_buffer = Some(texto.clone());
            self.handlers_dirty = true;
        }
        if cursor.is_some() {
            self.cursor_codigo = cursor;
        }
        cursor.map(|c| linha_e_coluna(&texto, c))
    }

    /// A coluna da esquerda na tela de código: as funções do `handlers.rs`, as que têm
    /// código primeiro. Um clique leva o editor até a função.
    pub(crate) fn draw_function_list(&mut self, ui: &mut egui::Ui) {
        if self.code_tab == CodeTab::Handlers {
            egui::TopBottomPanel::bottom("inserir_no_codigo")
                .resizable(true)
                .default_height(270.0)
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
                .show_inside(ui, |ui| self.draw_insert_panel(ui));
        }
        let funcoes =
            aether_codegen::funcoes_do_arquivo(self.handlers_buffer.as_deref().unwrap_or_default());
        panel::panel_header(ui, "Funções", |ui| {
            panel::info(
                ui,
                "Dê duplo clique num componente da prancheta para abrir a função dele.",
            );
            panel::chip(
                ui,
                &panel::plural(funcoes.len(), "função", "funções"),
                Tone::Neutral,
            );
        });
        let id_busca = egui::Id::new("code_function_search");
        let mut busca: String = ui.data(|d| d.get_temp(id_busca)).unwrap_or_default();
        ui.add(
            egui::TextEdit::singleline(&mut busca)
                .hint_text("buscar função")
                .desired_width(f32::INFINITY)
                .margin(vec2(8.0, 5.0)),
        );
        ui.data_mut(|d| d.insert_temp(id_busca, busca.clone()));
        let filtro = busca.trim().to_lowercase();
        let (vazias, escritas): (Vec<_>, Vec<_>) = funcoes
            .iter()
            .filter(|f| filtro.is_empty() || f.nome.to_lowercase().contains(&filtro))
            .partition(|f| f.stub);
        let mut ir = None;
        egui::ScrollArea::vertical()
            .id_salt("function_list")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for f in &escritas {
                    if panel::item(ui, &f.nome, &format!("linha {}", f.linha), false).clicked() {
                        ir = Some(f.linha);
                    }
                }
                if vazias.is_empty() {
                    return;
                }
                egui::CollapsingHeader::new(
                    RichText::new(format!("ainda vazias · {}", vazias.len()))
                        .size(11.5)
                        .color(MUTED),
                )
                .id_salt("empty_functions")
                .default_open(escritas.is_empty() || !filtro.is_empty())
                .show(ui, |ui| {
                    for f in &vazias {
                        if panel::item(ui, &f.nome, &format!("linha {}", f.linha), false).clicked()
                        {
                            ir = Some(f.linha);
                        }
                    }
                });
            });
        if let Some(linha) = ir {
            self.code_tab = CodeTab::Handlers;
            // A linha seguinte à declaração é o corpo: é ali que se começa a escrever.
            self.jump_fn = None;
            self.jump_linha = Some(linha + 1);
        }
    }

    /// O atalho de quem não decorou a API: escolhe o componente, clica no que quer fazer e
    /// a linha entra onde o cursor está.
    fn draw_insert_panel(&mut self, ui: &mut egui::Ui) {
        panel::panel_header(ui, "Inserir no código", |ui| {
            panel::info(ui, "A linha entra onde o cursor está no handlers.rs.");
        });
        let mut componentes = Vec::new();
        listar_componentes(&self.doc.root, &mut componentes);
        let id_escolha = egui::Id::new("insert_component");
        // Quem acabou de ser selecionado na prancheta já vem escolhido.
        let selecionado = self
            .selection
            .primary()
            .filter(|id| *id != self.doc.root.id);
        let guardado: Option<ComponentId> = ui.data(|d| d.get_temp(id_escolha));
        let mut escolhido = guardado
            .or(selecionado)
            .filter(|id| componentes.iter().any(|(outro, _, _)| outro == id))
            .or_else(|| componentes.first().map(|(id, _, _)| *id));
        let atual = componentes
            .iter()
            .find(|(id, _, _)| Some(*id) == escolhido)
            .cloned();
        egui::ComboBox::from_id_salt("insert_component_box")
            .width(ui.available_width())
            .truncate()
            .selected_text(
                atual
                    .as_ref()
                    .map_or("a tela não tem componentes", |(_, nome, _)| nome.as_str()),
            )
            .show_ui(ui, |ui| {
                for (id, nome, _) in &componentes {
                    if ui.selectable_label(escolhido == Some(*id), nome).clicked() {
                        escolhido = Some(*id);
                        ui.data_mut(|d| d.insert_temp(id_escolha, *id));
                    }
                }
            });
        let mut trecho = None;
        egui::ScrollArea::vertical()
            .id_salt("insert_snippets")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if let Some((_, nome, tipo)) = &atual {
                    for (rotulo, codigo) in trechos_do_componente(tipo, nome) {
                        if ui
                            .button(rotulo)
                            .on_hover_text(codigo.replace(MARCA, ""))
                            .clicked()
                        {
                            trecho = Some(codigo);
                        }
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new("do app").size(11.0).color(MUTED));
                for (rotulo, codigo) in trechos_do_app(&self.other_screens()) {
                    if ui
                        .button(rotulo)
                        .on_hover_text(codigo.replace(MARCA, ""))
                        .clicked()
                    {
                        trecho = Some(codigo);
                    }
                }
            });
        let Some(trecho) = trecho else {
            return;
        };
        let texto = self.handlers_buffer.clone().unwrap_or_default();
        let Some(cursor) = self.cursor_codigo else {
            self.message = "Clique dentro de uma função antes de inserir.".into();
            return;
        };
        let (novo, posicao) = inserir_trecho(&texto, cursor, &trecho);
        self.handlers_buffer = Some(novo);
        self.handlers_dirty = true;
        self.cursor_codigo = Some(posicao);
        self.cursor_pendente = Some(posicao);
    }

    pub(crate) fn caminho_dos_handlers(&self) -> PathBuf {
        self.app_dir().join("src").join("handlers.rs")
    }

    /// Lembra a versão do arquivo que o buffer conhece.
    pub(crate) fn marcar_disco(&mut self) {
        let caminho = self.caminho_dos_handlers();
        let quando = modificado_em(&caminho);
        self.handlers_disco = Some((caminho, quando));
    }

    /// Outro editor pode mexer no mesmo `handlers.rs`. Sem alteração aqui o IDE só
    /// relê; com alteração dos dois lados devolve `true` e o autor decide.
    pub(crate) fn vigiar_handlers(&mut self) -> bool {
        let caminho = self.caminho_dos_handlers();
        let mudou = self
            .handlers_disco
            .as_ref()
            .is_some_and(|(antes, quando)| *antes == caminho && *quando != modificado_em(&caminho));
        if mudou && !self.handlers_dirty {
            self.load_handlers();
            return false;
        }
        mudou
    }
}

/// Onde o cursor fica depois de inserir um trecho.
const MARCA: char = '‸';

/// (id, nome que o app usa, tipo) de cada componente da tela, na ordem da árvore.
fn listar_componentes(no: &ComponentNode, out: &mut Vec<(ComponentId, String, ComponentType)>) {
    for filho in &no.children {
        let nome = filho
            .name
            .clone()
            .unwrap_or_else(|| format!("{:?}", filho.component_type));
        out.push((filho.id, nome, filho.component_type.clone()));
        listar_componentes(filho, out);
    }
}

/// O código de costume de um componente, para a ajuda: as mesmas linhas do «Inserir no código».
pub(crate) fn exemplo_do_componente(tipo: &ComponentType, nome: &str) -> String {
    trechos_do_componente(tipo, nome)
        .into_iter()
        .map(|(rotulo, codigo)| format!("// {rotulo}\n{}", codigo.replace(MARCA, "")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn trechos_do_componente(tipo: &ComponentType, nome: &str) -> Vec<(&'static str, String)> {
    let n = format!("\"{}\"", nome.replace('\\', "\\\\").replace('"', "\\\""));
    let texto = [
        (
            "Ler o texto",
            format!("let texto = app.text({n}).unwrap_or_default().to_string();{MARCA}"),
        ),
        ("Mudar o texto", format!("app.set_text({n}, \"{MARCA}\");")),
    ];
    match tipo {
        ComponentType::CheckBox | ComponentType::Switch | ComponentType::RadioButton => vec![
            (
                "Se estiver marcado",
                format!("if app.checked({n}).unwrap_or_default() {{\n    {MARCA}\n}}"),
            ),
            ("Marcar", format!("app.set_checked({n}, true);{MARCA}")),
            ("Desmarcar", format!("app.set_checked({n}, false);{MARCA}")),
        ],
        ComponentType::Slider | ComponentType::ProgressBar => vec![
            (
                "Ler o valor",
                format!("let valor = app.value({n}).unwrap_or_default();{MARCA}"),
            ),
            ("Mudar o valor", format!("app.set_value({n}, {MARCA}0.0);")),
        ],
        ComponentType::ComboBox | ComponentType::ListView => vec![
            (
                "Ler o item escolhido",
                format!("let item = app.selected({n}).unwrap_or_default();{MARCA}"),
            ),
            (
                "Escolher um item",
                format!("app.set_selected({n}, {MARCA}0);"),
            ),
        ],
        ComponentType::PageControl => vec![
            (
                "Ler a aba aberta",
                format!("let aba = app.selected({n}).unwrap_or_default();{MARCA}"),
            ),
            ("Virar a aba", format!("app.set_selected({n}, {MARCA}0);")),
        ],
        ComponentType::Image => vec![
            ("Tirar foto aqui", format!("app.tirar_foto({n});{MARCA}")),
            (
                "Escolher da galeria",
                format!("app.escolher_foto({n});{MARCA}"),
            ),
            (
                "Se tiver foto",
                format!("if let Some(arquivo) = app.foto({n}) {{\n    {MARCA}\n}}"),
            ),
            (
                "Tirar a foto da tela",
                format!("app.mostrar_foto({n}, \"\");{MARCA}"),
            ),
        ],
        // Quem só guarda outros não tem texto para ler.
        ComponentType::Container | ComponentType::ScrollView | ComponentType::TabPage => Vec::new(),
        ComponentType::Text | ComponentType::TextInput | ComponentType::Memo => {
            let mut trechos: Vec<(&'static str, String)> = texto.into();
            trechos.push((
                "Escrever a localização",
                format!("app.pedir_localizacao({n});{MARCA}"),
            ));
            trechos
        }
        _ => texto.into(),
    }
}

fn trechos_do_app(telas: &[String]) -> Vec<(String, String)> {
    let mut out = vec![(
        "Mostrar mensagem".to_string(),
        format!("app.message(\"{MARCA}\");"),
    )];
    for tela in telas {
        out.push((
            format!("Abrir {tela}"),
            format!("app.push(\"{tela}\");{MARCA}"),
        ));
    }
    if !telas.is_empty() {
        out.push(("Voltar".to_string(), format!("app.back();{MARCA}")));
    }
    // O que o celular faz sem depender de um componente.
    let do_aparelho = [
        ("Vibrar", format!("app.vibrar(80);{MARCA}")),
        ("Compartilhar", format!("app.compartilhar(\"{MARCA}\");")),
        (
            "Abrir link",
            format!("app.abrir_link(\"https://{MARCA}\");"),
        ),
    ];
    out.extend(do_aparelho.map(|(rotulo, codigo)| (rotulo.to_string(), codigo)));
    out
}

/// Põe `trecho` na linha do cursor quando ela está em branco, ou numa linha nova logo abaixo,
/// já recuado. Devolve o texto e o cursor, em caracteres.
fn inserir_trecho(texto: &str, cursor: usize, trecho: &str) -> (String, usize) {
    let corte = byte_do_caractere(texto, cursor);
    let inicio = texto[..corte].rfind('\n').map_or(0, |i| i + 1);
    let fim = texto[corte..].find('\n').map_or(texto.len(), |i| corte + i);
    let linha = &texto[inicio..fim];
    let em_branco = linha.trim().is_empty();
    let mut recuo: String = linha.chars().take_while(|c| *c == ' ').collect();
    if !em_branco && linha.trim_end().ends_with('{') {
        recuo.push_str(&" ".repeat(RECUO));
    }
    let corpo = trecho.replace('\n', &format!("\n{recuo}"));
    let antes = if em_branco {
        format!("{}{recuo}", &texto[..inicio])
    } else {
        format!("{}\n{recuo}", &texto[..fim])
    };
    let ate_a_marca = corpo.find(MARCA).map_or(corpo.as_str(), |i| &corpo[..i]);
    let posicao = antes.chars().count() + ate_a_marca.chars().count();
    let corpo = corpo.replacen(MARCA, "", 1);
    (format!("{antes}{corpo}{}", &texto[fim..]), posicao)
}

fn modificado_em(caminho: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(caminho).and_then(|m| m.modified()).ok()
}

/// O editor com números de linha, realce e sem quebra. `ir_para` é a linha (0-based)
/// para onde o cursor e a rolagem devem ir neste quadro.
fn editor(
    ui: &mut egui::Ui,
    texto: &mut dyn egui::TextBuffer,
    sal: &str,
    ir_para: Option<usize>,
) -> egui::text_edit::TextEditOutput {
    let letra = egui::FontId::monospace(LETRA);
    let linhas = texto.as_str().split('\n').count();
    let digito = ui.fonts(|f| f.glyph_width(&letra, '0'));
    let margem = linhas.to_string().len().max(3) as f32 * digito + 20.0;
    let mut layouter = |ui: &egui::Ui, fonte: &str, _quebra: f32| {
        let job = realce(fonte, egui::FontId::monospace(LETRA));
        ui.fonts(|f| f.layout_job(job))
    };
    egui::ScrollArea::both()
        .id_salt(sal)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let altura = ui.available_height();
            let saida = ui
                .horizontal_top(|ui| {
                    ui.add_space(margem);
                    egui::TextEdit::multiline(texto)
                        .id_salt(sal)
                        .code_editor()
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .min_size(vec2(0.0, altura))
                        .layouter(&mut layouter)
                        .show(ui)
                })
                .inner;
            if let Some(linha) = ir_para
                && let Some(fileira) = saida.galley.rows.get(linha)
            {
                // O cursor entra no recuo do corpo, não na coluna zero.
                let inicio: usize = saida
                    .galley
                    .job
                    .text
                    .split('\n')
                    .take(linha)
                    .map(|l| l.chars().count() + 1)
                    .sum();
                let recuo = saida
                    .galley
                    .job
                    .text
                    .split('\n')
                    .nth(linha)
                    .map_or(0, |l| l.chars().take_while(|c| *c == ' ').count());
                let mut estado = saida.state.clone();
                estado
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(inicio + recuo))));
                estado.store(ui.ctx(), saida.response.id);
                saida.response.request_focus();
                let caixa = egui::Rect::from_min_size(
                    pos2(saida.galley_pos.x, saida.galley_pos.y + fileira.rect.top()),
                    vec2(1.0, fileira.rect.height()),
                );
                ui.scroll_to_rect(caixa, Some(egui::Align::Center));
            }
            pintar_margem(ui, &saida, margem, &letra);
            saida
        })
        .inner
}

/// A margem fica presa à esquerda: rolando para o lado, o número continua à vista.
fn pintar_margem(
    ui: &egui::Ui,
    saida: &egui::text_edit::TextEditOutput,
    margem: f32,
    letra: &egui::FontId,
) {
    let visivel = ui.clip_rect();
    let faixa = egui::Rect::from_min_max(
        visivel.min,
        pos2(visivel.left() + margem - 6.0, visivel.bottom()),
    );
    let linha_do_cursor = saida
        .response
        .has_focus()
        .then(|| saida.cursor_range.map(|c| c.primary.rcursor.row))
        .flatten();
    let pintor = ui.painter();
    pintor.rect_filled(faixa, 0.0, MARGEM_FUNDO);
    for (indice, fileira) in saida.galley.rows.iter().enumerate() {
        let meio = saida.galley_pos.y + fileira.rect.center().y;
        if meio < visivel.top() - LETRA || meio > visivel.bottom() + LETRA {
            continue;
        }
        let atual = linha_do_cursor == Some(indice);
        if atual {
            pintor.rect_filled(
                egui::Rect::from_min_max(
                    pos2(faixa.right(), saida.galley_pos.y + fileira.rect.top()),
                    pos2(visivel.right(), saida.galley_pos.y + fileira.rect.bottom()),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(17, 104, 95, 16),
            );
        }
        pintor.text(
            pos2(faixa.right() - 6.0, meio),
            egui::Align2::RIGHT_CENTER,
            indice + 1,
            letra.clone(),
            if atual {
                ACCENT
            } else {
                Papel::Comentario.cor()
            },
        );
    }
}

fn byte_do_caractere(texto: &str, indice: usize) -> usize {
    texto
        .char_indices()
        .nth(indice)
        .map_or(texto.len(), |(i, _)| i)
}

fn linha_e_coluna(texto: &str, cursor: usize) -> (usize, usize) {
    let antes = &texto[..byte_do_caractere(texto, cursor)];
    let linha = antes.matches('\n').count() + 1;
    let coluna = antes.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (linha, coluna)
}

/// Depois de um Enter: a linha nova herda o recuo da anterior, um nível a mais quando
/// ela abriu um bloco. Devolve o texto e a posição do cursor, em caracteres.
fn recuo_apos_enter(texto: &str, cursor: usize) -> Option<(String, usize)> {
    let corte = byte_do_caractere(texto, cursor);
    let antes = texto[..corte].strip_suffix('\n')?;
    let anterior = antes.rsplit('\n').next().unwrap_or("");
    let herdado = anterior.chars().take_while(|c| *c == ' ').count();
    let abriu = anterior.trim_end().ends_with(['{', '(', '[']);
    let novo = herdado + if abriu { RECUO } else { 0 };
    if novo == 0 {
        return None;
    }
    let mut meio = " ".repeat(novo);
    // `{|}` + Enter: o fecho desce para a própria linha e o cursor fica no meio.
    if abriu && texto[corte..].starts_with(['}', ')', ']']) {
        meio.push('\n');
        meio.push_str(&" ".repeat(herdado));
    }
    Some((
        format!("{}{meio}{}", &texto[..corte], &texto[corte..]),
        cursor + novo,
    ))
}

/// O Tab do editor insere `\t`; em Rust o recuo é de quatro espaços.
fn tab_vira_espacos(texto: &str, cursor: usize) -> Option<(String, usize)> {
    let corte = byte_do_caractere(texto, cursor);
    let antes = texto[..corte].strip_suffix('\t')?;
    Some((
        format!("{antes}{}{}", " ".repeat(RECUO), &texto[corte..]),
        cursor + RECUO - 1,
    ))
}

/// Onde o painel de código desce, em índice de linha (0-based). A linha dita do arquivo vence o
/// nome: quem clicou num eco da busca já sabe onde a palavra foi escrita, e o nome só é pedido
/// quando a linha não foi.
fn linha_alvo(texto: &str, nome: Option<&str>, linha: Option<usize>) -> Option<usize> {
    if let Some(numero) = linha {
        return Some(numero.saturating_sub(1));
    }
    let alvo = nome?;
    let agulha = format!("fn {alvo}(");
    let (indice, declaracao) = texto
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains(&agulha))?;
    // Como no Delphi: o cursor cai dentro do corpo, pronto para escrever.
    Some(if declaracao.trim_end().ends_with('{') {
        indice + 1
    } else {
        indice
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_linha_dita_manda_sobre_o_nome() {
        let texto = "pub fn salvar(app: &mut App) {\n    app.message(\"salvar\");\n}\n";
        assert_eq!(linha_alvo(texto, Some("salvar"), Some(9)), Some(8));
        assert_eq!(linha_alvo(texto, Some("salvar"), None), Some(1), "no corpo");
        assert_eq!(linha_alvo(texto, None, None), None);
    }

    /// A linha 1 não desce para a zero nem para índice negativo: o deslocamento de dois que
    /// centraliza a linha é cortado na pintura, não aqui.
    #[test]
    fn linha_um_para_na_primeira_linha_e_a_zero_nao_inventa_salto() {
        assert_eq!(linha_alvo("a\nb\n", None, Some(1)), Some(0));
        assert_eq!(linha_alvo("a\nb\n", None, Some(0)), Some(0));
        assert_eq!(
            linha_alvo(
                "use x;\n\nfn ajuda(app: &mut App) {}\n",
                Some("ajuda"),
                None
            ),
            Some(2),
            "o nome acha a declaração, não o uso em comentário"
        );
    }

    #[test]
    fn enter_herda_o_recuo_e_abre_o_bloco() {
        // cursor logo depois do '\n' recém-digitado
        let (texto, cursor) = recuo_apos_enter("fn a() {\n", 9).unwrap();
        assert_eq!((texto.as_str(), cursor), ("fn a() {\n    ", 13));
        let (texto, cursor) = recuo_apos_enter("fn a() {\n}", 9).unwrap();
        assert_eq!((texto.as_str(), cursor), ("fn a() {\n    \n}", 13));
        let (texto, _) = recuo_apos_enter("    ç();\n", 9).unwrap();
        assert_eq!(texto, "    ç();\n    ");
        assert_eq!(recuo_apos_enter("use x;\n", 7), None);
    }

    #[test]
    fn tab_vira_quatro_espacos() {
        let (texto, cursor) = tab_vira_espacos("é\tx", 2).unwrap();
        assert_eq!((texto.as_str(), cursor), ("é    x", 5));
        assert_eq!(tab_vira_espacos("ab", 1), None);
    }

    #[test]
    fn o_trecho_entra_na_linha_vazia_ou_logo_abaixo() {
        // corpo recém-criado: cursor no fim da linha só com o recuo
        let (texto, cursor) = inserir_trecho("fn a() {\n    \n}\n", 13, "app.message(\"‸\");");
        assert_eq!(texto, "fn a() {\n    app.message(\"\");\n}\n");
        assert_eq!(cursor, 26, "o cursor fica entre as aspas");
        let (texto, _) = inserir_trecho("fn a() {\n    x();\n}", 11, "app.back();‸");
        assert_eq!(texto, "fn a() {\n    x();\n    app.back();\n}");
        let (texto, _) = inserir_trecho("fn a() {\n}", 3, "if ok {\n    ‸\n}");
        assert_eq!(texto, "fn a() {\n    if ok {\n        \n    }\n}");
    }

    #[test]
    fn os_trechos_usam_o_nome_do_componente() {
        let trechos = trechos_do_componente(&ComponentType::CheckBox, "Aceito \"sim\"");
        assert!(
            trechos[0].1.contains(r#"app.checked("Aceito \"sim\"")"#),
            "{trechos:?}"
        );
        let trechos = trechos_do_componente(&ComponentType::TextInput, "Nome");
        assert!(trechos[0].1.starts_with("let texto = app.text(\"Nome\")"));
    }

    #[test]
    fn linha_e_coluna_contam_caracteres() {
        assert_eq!(linha_e_coluna("ação\nfim", 4), (1, 5));
        assert_eq!(linha_e_coluna("ação\nfim", 6), (2, 2));
    }

    /// Projeto recém-aberto com a tela de código visível: o editor lê o arquivo antes de
    /// desenhar, em vez de criar um buffer vazio que apagaria o código na geração.
    #[test]
    fn a_tela_de_codigo_nunca_abre_em_branco() {
        let mut app = AetherIde {
            code_window: true,
            ..Default::default()
        };
        assert!(app.handlers_buffer.is_none());
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(entrada, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.draw_code_view(ui));
        });
        let buffer = app.handlers_buffer.expect("buffer carregado");
        assert!(
            buffer.contains("use aether_runtime::prelude::*;"),
            "{buffer}"
        );
        assert!(!app.handlers_dirty);
    }
}
