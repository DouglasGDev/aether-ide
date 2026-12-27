//! A carcaça da janela: menu, barra de ferramentas, as três colunas,
//! a barra de estado e os atalhos. É o que o `update()` desenhava inline.

use crate::*;

/// Componentes, prancheta e propriedades lado a lado pedem isto.
const LARGURA_DOS_DOIS_PAINEIS: f32 = 880.0;

impl AetherIde {
    /// A barra de menu: os comandos por extenso, com o estado nos chips.
    pub(crate) fn draw_menu_bar(&mut self, ctx: &egui::Context, panel_frame: egui::Frame) {
        egui::TopBottomPanel::top("menu_bar")
                .frame(panel_frame)
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        // Encaixada, a marca é a de quem hospeda.
                        if !self.encaixada() {
                        let (mark, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                        ui.painter().rect_filled(mark, 5.0, ACCENT);
                        ui.painter().text(
                            mark.center() + egui::vec2(0.0, 0.5),
                            egui::Align2::CENTER_CENTER,
                            "A",
                            egui::FontId::proportional(12.5),
                            SURFACE,
                        );
                        ui.label(egui::RichText::new("Aether").size(14.5).strong());
                        ui.add_space(10.0);
                        }
                        egui::menu::bar(ui, |ui| {
                            ui.menu_button("Arquivo", |ui| {
                                // Encaixada, o projeto é o de quem hospeda.
                                let livre = !self.encaixada();
                                if livre && ui.button("Novo projeto").clicked() {
                                    self.request_new();
                                    ui.close_menu();
                                }
                                if livre && ui.button("Abrir projeto…").clicked() {
                                    self.request_file(FileAction::Open);
                                    ui.close_menu();
                                }
                                if livre && ui
                                    .button("Abrir o projeto de teste")
                                    .on_hover_text("A cópia do exemplo que fica em workspace/")
                                    .clicked()
                                {
                                    if self.pendente() {
                                        self.message =
                                            "Salve antes de abrir o projeto de teste.".into();
                                    } else {
                                        self.abrir_teste();
                                    }
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Salvar tudo     Ctrl+S")
                                    .on_hover_text("Grava cada tela no arquivo do projeto.")
                                    .clicked()
                                {
                                    self.save_shortcut();
                                    ui.close_menu();
                                }
                                if livre && ui.button("Salvar projeto como…").clicked() {
                                    self.request_file(FileAction::Save);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .button("Gerar projeto Rust…     Ctrl+G")
                                    .on_hover_text(
                                        "Escreve Cargo.toml, src/main.rs, src/ui.rs e src/theme.rs; src/handlers.rs é seu",
                                    )
                                    .clicked()
                                {
                                    self.generate_project();
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Ver código da tela     F12")
                                    .on_hover_text(
                                        "Abre handlers.rs (editável), ui.rs e theme.rs (gerados) da tela atual",
                                    )
                                    .clicked()
                                {
                                    self.toggle_code();
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("Editar", |ui| {
                                if ui
                                    .add_enabled(
                                        self.history.can_undo(),
                                        egui::Button::new("Desfazer     Ctrl+Z"),
                                    )
                                    .clicked()
                                {
                                    self.flush_inspector();
                                    self.undo_step();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.history.can_redo(),
                                        egui::Button::new("Refazer     Ctrl+Shift+Z"),
                                    )
                                    .clicked()
                                {
                                    self.redo_step();
                                    ui.close_menu();
                                }
                                ui.separator();
                                let tem_selecao = self.selection.count() > 0;
                                let tem_copias = !self.clipboard.is_empty();
                                if ui
                                    .add_enabled(tem_selecao, egui::Button::new("Copiar     Ctrl+C"))
                                    .on_hover_text("Área de transferência do IDE — cola no mesmo documento.")
                                    .clicked()
                                {
                                    self.copy_selection();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(tem_copias, egui::Button::new("Colar      Ctrl+V"))
                                    .clicked()
                                {
                                    self.paste_clipboard();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(tem_selecao, egui::Button::new("Duplicar   Ctrl+D"))
                                    .on_hover_text("Cópia deslocada 16 px, com nomes novos — um Ctrl+Z desfaz.")
                                    .clicked()
                                {
                                    self.duplicate_selection();
                                    ui.close_menu();
                                }
                                ui.separator();
                                let multi = self.selection.count() >= 2;
                                ui.add_enabled_ui(multi, |ui| {
                                    for op in [
                                        AlignOp::Left,
                                        AlignOp::Right,
                                        AlignOp::Top,
                                        AlignOp::Bottom,
                                        AlignOp::CenterH,
                                        AlignOp::CenterV,
                                        AlignOp::DistributeH,
                                        AlignOp::DistributeV,
                                    ] {
                                        if ui
                                            .button(format!("Alinhar · {}", op.label()))
                                            .on_hover_text(
                                                "Requer 2+ componentes selecionados (Ctrl+clique)",
                                            )
                                            .clicked()
                                        {
                                            self.align_selection(op);
                                            ui.close_menu();
                                        }
                                    }
                                });
                                ui.separator();
                                ui.add_enabled_ui(tem_selecao, |ui| {
                                    if ui
                                        .button("Trazer p/ frente   Ctrl+Shift+F")
                                        .on_hover_text(
                                            "Ordem de pintura do canvas: o último filho do pai desenha por cima.",
                                        )
                                        .clicked()
                                    {
                                        self.order_selection(true);
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button("Enviar para trás    Ctrl+Shift+B")
                                        .on_hover_text("Empurra a seleção para o fundo da pilha do pai.")
                                        .clicked()
                                    {
                                        self.order_selection(false);
                                        ui.close_menu();
                                    }
                                    if ui
                                        .button("Selecionar tudo      Ctrl+A")
                                        .on_hover_text("Pega os componentes do topo da tela.")
                                        .clicked()
                                    {
                                        self.select_all();
                                        ui.close_menu();
                                    }
                                });
                                ui.separator();
                                if ui
                                    .add_enabled(
                                        tem_selecao,
                                        egui::Button::new("Guardar como componente…"),
                                    )
                                    .on_hover_text("Põe a seleção em «Meus componentes», na paleta.")
                                    .clicked()
                                {
                                    self.pedir_nome_do_modelo();
                                    ui.close_menu();
                                }
                            })
                            .response
                            .on_hover_text("Setas movem · Shift+setas esticam · Ctrl+seta anda 1 px");
                            ui.menu_button("Projeto", |ui| {
                                let cabeca = self.project.name.clone();
                                let telas = self.project.screens.len();
                                let inicial = self.project.start.clone();
                                panel::panel_header(ui, &cabeca, |ui| {
                                    panel::chip(
                                        ui,
                                        &panel::plural(telas, "tela", "telas"),
                                        panel::Tone::Neutral,
                                    );
                                    panel::chip(ui, &format!("inicial {inicial}"), panel::Tone::Accent);
                                });
                                ui.separator();
                                if ui
                                    .button("Nova tela")
                                    .on_hover_text(
                                        "Uma tela nova no projeto",
                                    )
                                    .clicked()
                                {
                                    self.add_screen("Tela");
                                    ui.close_menu();
                                }
                                let ativa = self.screen_active.clone();
                                if ui.button("Duplicar tela").clicked() {
                                    self.duplicate_screen(&ativa);
                                    ui.close_menu();
                                }
                                if ui.button("Renomear tela…").clicked() {
                                    self.renaming = Some((ativa.clone(), ativa.clone()));
                                    ui.close_menu();
                                }
                                ui.add_enabled_ui(self.project.screens.len() > 1, |ui| {
                                    if ui.button("Remover tela…").clicked() {
                                        self.confirm_delete_screen = Some(ativa.clone());
                                        ui.close_menu();
                                    }
                                });
                                if ui
                                    .button("Subir tela")
                                    .on_hover_text("Muda a ordem das abas e do manifesto.")
                                    .clicked()
                                {
                                    self.project.move_screen(&ativa, -1);
                                    ui.close_menu();
                                }
                                if ui.button("Descer tela").clicked() {
                                    self.project.move_screen(&ativa, 1);
                                    ui.close_menu();
                                }
                                ui.separator();
                                ui.label(
                                    RichText::new("Tela inicial do app")
                                        .size(10.5)
                                        .color(MUTED),
                                );
                                let telas: Vec<String> =
                                    self.project.screens.iter().map(|t| t.name.clone()).collect();
                                for nome in telas {
                                    let sel = self.project.is_start(&nome);
                                    if ui.selectable_label(sel, nome.clone()).clicked() {
                                        self.set_start_screen(&nome);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                if ui
                                    .button(format!(
                                        "Fontes de dados{}…",
                                        if self.project.sources.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {}", self.project.sources.len())
                                        }
                                    ))
                                    .on_hover_text(
                                        "Banco do app: colunas, registros e importação de CSV. Ligue o campo no inspetor, aba Propriedades.",
                                    )
                                    .clicked()
                                {
                                    self.data_window = true;
                                    self.data_refresh = 0;
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Temas e aparência…")
                                    .on_hover_text("Trocar as cores e os cantos do app inteiro")
                                    .clicked()
                                {
                                    self.theme_window = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Ícone do app…")
                                    .on_hover_text("A imagem que o celular mostra para o app")
                                    .clicked()
                                {
                                    self.abrir_icone();
                                    ui.close_menu();
                                }
                                let bibliotecas = match self.project.bibliotecas.len() {
                                    0 => "Bibliotecas…".to_string(),
                                    n => format!("Bibliotecas · {n}…"),
                                };
                                if ui
                                    .button(bibliotecas)
                                    .on_hover_text("Instalar um pacote do crates.io no app")
                                    .clicked()
                                {
                                    self.bibliotecas.aberta = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Navegação do app…")
                                    .on_hover_text(
                                        "Mapa de telas: para onde cada ação vai e o que está sem destino",
                                    )
                                    .clicked()
                                {
                                    self.nav_window = true;
                                    self.nav_refresh = 0;
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Ações do app…")
                                    .on_hover_text(
                                        "Buscador de ações: que função cada evento chama, onde ela está e como criá-la",
                                    )
                                    .clicked()
                                {
                                    self.acoes_window = true;
                                    self.acoes_refresh = 0;
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("Ferramentas", |ui| {
                                if ui
                                    .button("Tema…")
                                    .on_hover_text(
                                        "Tokens de cor, raio, fonte e sombra da aplicação inteira",
                                    )
                                    .clicked()
                                {
                                    self.theme_window = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Biblioteca de estilos…")
                                    .on_hover_text("Classes nomeadas: um nome, vários utilitários")
                                    .clicked()
                                {
                                    self.styles_window = true;
                                    ui.close_menu();
                                }
                                let presets = aether_core::class_names(&self.doc.styles);
                                let some = self.selection.count() > 0;
                                ui.add_enabled_ui(some && !presets.is_empty(), |ui| {
                                    ui.menu_button("Aplicar estilo à seleção", |ui| {
                                        for preset in presets {
                                            if ui
                                                .button(format!("· {preset}"))
                                                .on_hover_text(
                                                    "Acrescenta a classe aos selecionados, num undo só",
                                                )
                                                .clicked()
                                            {
                                                self.apply_class_to_selection(&preset);
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                });
                                if ui
                                    .button("Opções…")
                                    .on_hover_text(
                                        "Grid, snap e ordem de tabulação — salvos entre sessões",
                                    )
                                    .clicked()
                                {
                                    self.options_window = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .checkbox(
                                        &mut self.options.show_tab_order,
                                        "Mostrar ordem de tabulação",
                                    )
                                    .on_hover_text(
                                        "Numera os componentes que recebem foco, na ordem do Tab no runtime",
                                    )
                                    .changed()
                                {
                                    let _ = save_options(&self.options);
                                }
                            });
                            ui.menu_button("Ajuda", |ui| {
                                if ui.button("Documentação      F1").clicked() {
                                    self.abrir_ajuda();
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("Executar", |ui| {
                                if ui
                                    .button("Rodar      F5")
                                    .on_hover_text(
                                        "Gera o projeto e abre o app no runtime nativo, com console de build.",
                                    )
                                    .clicked()
                                {
                                    self.run_project();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.run_child.is_some(),
                                        egui::Button::new("Parar      Ctrl+F5"),
                                    )
                                    .clicked()
                                {
                                    self.stop_project();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .button("Ver no celular (QR)…")
                                    .on_hover_text(
                                        "O celular acompanha o que você desenha, sem compilar.",
                                    )
                                    .clicked()
                                {
                                    self.abrir_celular();
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Gerar APK (Android)")
                                    .on_hover_text("Cria o arquivo de instalação do app.")
                                    .clicked()
                                {
                                    self.gerar_apk(false);
                                    ui.close_menu();
                                }
                                if ui
                                    .button("Instalar no celular (USB)")
                                    .on_hover_text(
                                        "Gera o APK, instala no celular ligado pelo cabo e abre.",
                                    )
                                    .clicked()
                                {
                                    self.gerar_apk(true);
                                    ui.close_menu();
                                }
                                if ui.button("Mostrar a saída").clicked() {
                                    self.saida.visivel = true;
                                    ui.close_menu();
                                }
                                if ui.button("Gerar projeto  Ctrl+G").clicked() {
                                    self.generate_project();
                                    ui.close_menu();
                                }
                                let achados = self.relatorio.achados.len();
                                if ui
                                    .button(format!(
                                        "Validar o app   F6{}",
                                        if achados == 0 {
                                            String::new()
                                        } else {
                                            format!("   · {achados}")
                                        }
                                    ))
                                    .on_hover_text(
                                        "Roda o desenho na sonda: clica cada ação e confere a tela, \
                                         o registro da fonte e a letra — sem abrir janela.",
                                    )
                                    .clicked()
                                {
                                    self.validar_app();
                                    ui.close_menu();
                                }
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(
                                    Path::new(&self.file_path)
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy(),
                                )
                                .color(MUTED)
                                .size(12.0),
                            )
                            .on_hover_text(&self.file_path);
                        });
                    });
                });
    }

    /// A barra de ferramentas: uma âncora escrita (Rodar) e o resto em glifos.
    pub(crate) fn draw_toolbar(&mut self, ctx: &egui::Context, panel_frame: egui::Frame) {
        egui::TopBottomPanel::top("toolbar")
            .frame(panel_frame.stroke(egui::Stroke::new(1.0, BORDER)))
            .show(ctx, |ui| {
                // A barra tem uma âncora escrita só — Rodar — e o resto é glifo
                // com nome no hover. Os comandos por extenso continuam no menu.
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    panel::tool_group(ui, |ui| {
                        if !self.encaixada()
                            && design::action(ui, Icon::New, "Novo", true, false)
                                .on_hover_text("Novo projeto · descarta o que não foi salvo")
                                .clicked()
                        {
                            self.request_new();
                        }
                        if !self.encaixada()
                            && design::action(ui, Icon::Open, "Abrir", true, false)
                                .on_hover_text("Abrir .aether ou .aetherproj")
                                .clicked()
                        {
                            self.request_file(FileAction::Open);
                        }
                        if design::action(ui, Icon::Save, "Salvar", self.pendente(), false)
                            .on_hover_text("Salvar tudo · Ctrl+S")
                            .clicked()
                        {
                            self.save_shortcut();
                        }
                        let (icone, nome) = if self.code_window {
                            (Icon::Pointer, "Design")
                        } else {
                            (Icon::Code, "Código")
                        };
                        if design::action(ui, icone, nome, true, false)
                            .on_hover_text("Alternar entre a prancheta e o código · F12")
                            .clicked()
                        {
                            self.toggle_code();
                        }
                    });
                    panel::tool_group(ui, |ui| {
                        if design::action(ui, Icon::Undo, "", self.history.can_undo(), false)
                            .on_hover_text("Desfazer · Ctrl+Z")
                            .clicked()
                        {
                            self.flush_inspector();
                            self.undo_step();
                        }
                        if design::action(ui, Icon::Redo, "", self.history.can_redo(), false)
                            .on_hover_text("Refazer · Ctrl+Y")
                            .clicked()
                        {
                            self.redo_step();
                        }
                    });
                    // Alinhar só existe quando há o que alinhar: oito botões apagados
                    // empurravam o resto da barra para fora e não diziam nada.
                    if self.selection.count() >= 2 && !self.code_window {
                        panel::tool_group(ui, |ui| {
                            for op in [
                                AlignOp::Left,
                                AlignOp::Right,
                                AlignOp::Top,
                                AlignOp::Bottom,
                                AlignOp::CenterH,
                                AlignOp::CenterV,
                                AlignOp::DistributeH,
                                AlignOp::DistributeV,
                            ] {
                                if design::action(ui, design::align_icon(&op), "", true, false)
                                    .on_hover_text(op.label())
                                    .clicked()
                                {
                                    self.align_selection(op);
                                }
                            }
                        });
                    }
                    panel::tool_group(ui, |ui| {
                        let rodando = self.run_child.is_some();
                        let icone = if rodando { Icon::Stop } else { Icon::Play };
                        if design::action(
                            ui,
                            icone,
                            if rodando { "Parar" } else { "Rodar" },
                            true,
                            !rodando,
                        )
                        .on_hover_text(if rodando {
                            "O app está aberto · Ctrl+F5 fecha"
                        } else {
                            "Gerar e abrir o app no runtime nativo · F5"
                        })
                        .clicked()
                        {
                            if rodando {
                                self.stop_project();
                            } else {
                                self.run_project();
                            }
                        }
                        let achados = self.relatorio.achados.len();
                        if design::action(ui, Icon::Phone, "Celular", true, false)
                            .on_hover_text("Ver no celular · leia o QR code")
                            .clicked()
                        {
                            self.abrir_celular();
                        }
                        if design::action(ui, Icon::Validate, "", true, false)
                            .on_hover_text("Validar o app na sonda · F6")
                            .clicked()
                        {
                            self.validar_app();
                        }
                        if achados > 0 {
                            panel::chip(ui, &achados.to_string(), panel::Tone::Bad);
                        }
                    });
                    panel::tool_group(ui, |ui| {
                        if design::action(ui, Icon::Data, "", true, false)
                            .on_hover_text(format!(
                                "Fontes de dados · {} no projeto",
                                self.project.sources.len()
                            ))
                            .clicked()
                        {
                            self.data_window = true;
                            self.data_refresh = 0;
                        }
                        if design::action(ui, Icon::Route, "", true, false)
                            .on_hover_text("Navegação do app · para onde cada ação vai")
                            .clicked()
                        {
                            self.nav_window = true;
                            self.nav_refresh = 0;
                        }
                        if design::action(ui, Icon::Button, "", true, false)
                            .on_hover_text(
                                "Ações do app · que função cada botão chama e onde ela está",
                            )
                            .clicked()
                        {
                            self.acoes_window = true;
                            self.acoes_refresh = 0;
                        }
                        if design::action(ui, Icon::Theme, "", true, false)
                            .on_hover_text("Tema · tokens de cor, raio, fonte e sombra")
                            .clicked()
                        {
                            self.theme_window = true;
                        }
                        if design::action(ui, Icon::Layers, "", true, false)
                            .on_hover_text("Biblioteca de estilos · classes nomeadas")
                            .clicked()
                        {
                            self.styles_window = true;
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{}%", (self.canvas.zoom * 100.0).round()))
                                .monospace()
                                .color(MUTED),
                        );
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 96.0;
                            ui.add(
                                egui::Slider::new(&mut self.canvas.zoom, 0.4..=1.4)
                                    .show_value(false),
                            )
                            .on_hover_text("Zoom da prancheta");
                        });
                    });
                });
            });
    }

    /// A barra de estado: a mensagem do último gesto e os contadores do projeto.
    pub(crate) fn draw_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let message_width = (ui.available_width() - 210.0).max(0.0);
                    ui.add_sized(
                        [message_width, 20.0],
                        egui::Label::new(
                            egui::RichText::new(&self.message).size(11.0).color(MUTED),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.message);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let sujo = self.pendente();
                        panel::chip(
                            ui,
                            if sujo { "não salvo" } else { "salvo" },
                            if sujo { Tone::Warn } else { Tone::Neutral },
                        );
                        panel::chip(
                            ui,
                            &if self.options.snap {
                                format!("snap {} px", self.options.snap_px)
                            } else {
                                "snap off".into()
                            },
                            Tone::Neutral,
                        )
                        .on_hover_text("Grade e encaixe ficam em Opções do IDE");
                    });
                });
            });
    }

    /// A coluna da esquerda: a paleta em cima, a Estrutura embaixo.
    /// Sem largura para os dois painéis e a prancheta. Só acontece encaixada.
    fn estreita(ctx: &egui::Context) -> bool {
        ctx.screen_rect().width() < LARGURA_DOS_DOIS_PAINEIS
    }

    pub(crate) fn draw_toolbox(&mut self, ctx: &egui::Context) {
        if Self::estreita(ctx) && !self.code_window {
            return;
        }
        egui::SidePanel::left("toolbox")
            .default_width(224.0)
            .min_width(204.0)
            .max_width(300.0)
            .frame(egui::Frame::new().fill(SURFACE))
            .show(ctx, |ui| self.toolbox(ui));
    }

    fn toolbox(&mut self, ui: &mut egui::Ui) {
        if self.code_window {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(SURFACE).inner_margin(12))
                .show_inside(ui, |ui| self.draw_function_list(ui));
            return;
        }
        egui::TopBottomPanel::bottom("structure_panel")
            .default_height((ui.available_height() - 400.0).clamp(160.0, 280.0))
            .min_height(160.0)
            .resizable(true)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(12)
                    .stroke(egui::Stroke::new(1.0, BORDER)),
            )
            .show_inside(ui, |ui| {
                self.draw_structure(ui);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(SURFACE).inner_margin(12))
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("palette_scroll")
                    .show(ui, |ui| {
                        self.draw_meus_componentes(ui);
                        self.paleta.draw(ui);
                    });
            });
    }

    /// A coluna da direita: o inspetor do selecionado e o cabeçalho do documento.
    pub(crate) fn draw_inspector(&mut self, ctx: &egui::Context) {
        // Escrevendo código a largura vale mais que as propriedades.
        if self.code_window {
            return;
        }
        // Um de cada vez, e do mesmo lado: a prancheta não anda debaixo do clique que seleciona.
        if Self::estreita(ctx) && self.selection.count() == 0 {
            egui::SidePanel::right("toolbox_estreita")
                .exact_width(280.0)
                .frame(
                    egui::Frame::new()
                        .fill(SURFACE)
                        .stroke(egui::Stroke::new(1.0, BORDER)),
                )
                .show(ctx, |ui| self.toolbox(ui));
            return;
        }
        egui::SidePanel::right("inspector")
            .default_width(300.0)
            .min_width(280.0)
            .max_width(380.0)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(12)
                    .stroke(egui::Stroke::new(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                let marcados = self.selection.count();
                let rotulo = self
                    .selection
                    .primary()
                    .and_then(|id| self.doc.root.find(id))
                    .map(|no| {
                        no.name.clone().unwrap_or_else(|| {
                            design::component_name(&no.component_type).to_string()
                        })
                    });
                panel::panel_header(ui, "Propriedades", |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if marcados > 1 {
                        panel::chip(
                            ui,
                            &panel::plural(marcados, "selecionado", "selecionados"),
                            Tone::Accent,
                        );
                    } else if let Some(rotulo) = &rotulo {
                        panel::chip(ui, &panel::compacta(rotulo, 16), Tone::Accent)
                            .on_hover_text(rotulo);
                    }
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .id_salt(egui::Id::new("inspector_scroll"))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // Sem seleção, o que há para ajustar é a própria tela.
                        let is_root = self
                            .selection
                            .primary()
                            .is_none_or(|id| id == self.doc.root.id);
                        if is_root {
                            let mut name = self.doc.name.clone();
                            panel::group(
                                ui,
                                "Tela",
                                Some("o quadro que o runtime abre — o resto é componente"),
                                |ui| {
                                    panel::row(ui, "nome", 190.0, |ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut name)
                                                .desired_width(190.0)
                                                .hint_text("Nome da tela"),
                                        )
                                    })
                                    .on_hover_text("Vira a função `tela_*` no código gerado");
                                },
                            );
                            if name != self.doc.name {
                                let anterior = self.doc.name.clone();
                                self.doc.name = name.clone();
                                self.sync_screen_name(&anterior);
                            }
                            ui.columns(2, |columns| {
                                let sizes = [
                                    ("Largura", &mut self.doc.metadata.target_width),
                                    ("Altura", &mut self.doc.metadata.target_height),
                                ];
                                for (ui, (label, value)) in columns.iter_mut().zip(sizes) {
                                    let label_response = ui
                                        .label(egui::RichText::new(label).size(12.0).color(MUTED));
                                    let response = ui
                                        .add_sized(
                                            [ui.available_width(), 26.0],
                                            egui::DragValue::new(value)
                                                .range(100.0..=4096.0)
                                                .suffix(" px"),
                                        )
                                        .labelled_by(label_response.id);
                                    if response.changed() {
                                        self.message = "Tamanho da tela alterado".into();
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }
                        // O arquivo é lido uma vez e relido só quando muda no disco.
                        if self.handlers_buffer.is_none() {
                            self.load_handlers();
                        } else {
                            self.vigiar_handlers();
                        }
                        let node = self
                            .selection
                            .primary()
                            .and_then(|id| self.doc.root.find(id));
                        let updates = {
                            self.inspector.screens = self.other_screens();
                            if self.fontes_dirty {
                                self.inspector.fontes = self.project.sources.clone();
                                self.fontes_dirty = false;
                            }
                            let fonte = self.handlers_buffer.as_deref().unwrap_or_default();
                            self.inspector.funcoes = aether_codegen::funcoes_do_arquivo(fonte)
                                .into_iter()
                                .filter(|f| f.alcanca())
                                .map(|f| f.nome)
                                .collect();
                            self.inspector.nomes = panels::acoes::nomes_para_inspetor(
                                &self.doc,
                                &aether_codegen::funcoes_escritas(fonte),
                            );
                            let hints = aether_inspector::StyleHints::new(&self.doc);
                            self.inspector.draw(ui, node, is_root, &hints)
                        };
                        for update in updates {
                            self.history.execute(
                                Box::new(UpdateComponentCommand::new(update)),
                                &mut self.doc,
                            );
                        }
                        if let Some((id, event)) = self.inspector.take_pending_handler() {
                            self.open_handler_for(id, &event);
                        }
                        if let Some(busca) = self.inspector.take_pending_acoes() {
                            self.acoes_busca = busca;
                            self.acoes_filtro = FiltroAcao::Todas;
                            self.acoes_window = true;
                            self.acoes_refresh = 0;
                        }
                    });
            });
    }

    /// O painel central: a prancheta com o estado do rodapé em volta.
    pub(crate) fn draw_central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("document_tab")
                    .frame(
                        egui::Frame::new()
                            .fill(SURFACE)
                            .inner_margin(egui::Margin::symmetric(12, 4)),
                    )
                    .show_inside(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            let (icon, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                            design::paint_icon(ui.painter(), icon, Icon::Container, ACCENT);
                            let acao = self.draw_screen_tabs(ui);
                            if let Some(acao) = acao {
                                self.apply_screen_action(acao);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let previa = self.canvas.janela_previa();
                                    let moldura = previa.unwrap_or(egui::vec2(
                                        self.doc.metadata.target_width,
                                        self.doc.metadata.target_height,
                                    ));
                                    panel::chip(
                                        ui,
                                        &format!("{} × {}", moldura.x as u32, moldura.y as u32),
                                        if previa.is_some() {
                                            Tone::Accent
                                        } else {
                                            Tone::Neutral
                                        },
                                    )
                                    .on_hover_text(
                                        if previa.is_some() {
                                            "Janela em prévia · Esc volta ao tamanho do quadro"
                                        } else {
                                            "Tamanho do quadro · se mexe na aba Tela"
                                        },
                                    );
                                },
                            );
                        });
                    });
                if self.code_window {
                    self.draw_code_view(ui);
                    return;
                }
                egui::ScrollArea::both().show(ui, |ui| {
                    let options = self.canvas_options();
                    // A prancheta pinta a conta do app, não uma cópia da regra: o retrato é o
                    // documento congelado (o `draw` vai mexer nele) e só existe onde há conta a
                    // fazer — tela toda absoluta custa zero.
                    let retrato = self
                        .canvas
                        .precisa_de_conta(&self.doc)
                        .then(|| self.doc.clone());
                    let conta = |forma: egui::Vec2| -> HashMap<ComponentId, aether_core::BoxF> {
                        let Some(doc) = &retrato else {
                            return HashMap::new();
                        };
                        aether_runtime::design::retangulos_do_documento(
                            doc,
                            aether_runtime::layout::RectF::new(0.0, 0.0, forma.x, forma.y),
                        )
                        .into_iter()
                        .map(|(id, rect)| (id, aether_core::BoxF::from(rect)))
                        .collect()
                    };
                    self.canvas.draw(
                        ui,
                        &mut self.doc,
                        &mut self.selection,
                        &mut self.history,
                        &options,
                        &conta,
                    );
                    if let Some(id) = self.canvas.pending_open_code.take() {
                        self.open_default_handler(id);
                    }
                });
            });
    }

    /// Os atalhos de teclado que não passam pela barra de menu.
    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context, text_editing: bool) {
        if self.file_dialog.is_none() && !self.confirm_new && self.confirm_gravar.is_none() {
            if !text_editing && !self.code_window {
                if ctx.input(|i| {
                    i.modifiers.ctrl
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z)))
                }) {
                    self.redo_step();
                } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
                    self.undo_step();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::C)) {
                    self.copy_selection();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::V)) {
                    self.paste_clipboard();
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                    self.duplicate_selection();
                }
                let seta = ctx.input(|i| {
                    let eixo = |frente: egui::Key, tras: egui::Key| -> f32 {
                        (i.key_pressed(frente) as i8 - i.key_pressed(tras) as i8) as f32
                    };
                    (
                        eixo(egui::Key::ArrowRight, egui::Key::ArrowLeft),
                        eixo(egui::Key::ArrowDown, egui::Key::ArrowUp),
                        i.modifiers.shift,
                        i.modifiers.ctrl,
                    )
                });
                if seta.0 != 0.0 || seta.1 != 0.0 {
                    let passo = if seta.3 {
                        1.0
                    } else {
                        self.options.snap_px.max(1.0)
                    };
                    let op = if seta.2 {
                        NudgeOp::Resize {
                            dw: seta.0,
                            dh: seta.1,
                        }
                    } else {
                        NudgeOp::Move {
                            dx: seta.0,
                            dy: seta.1,
                        }
                    };
                    self.nudge_selection(op, passo);
                }
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::A)) {
                    self.select_all();
                }
                if ctx
                    .input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::F))
                {
                    self.order_selection(true);
                }
                if ctx
                    .input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::B))
                {
                    self.order_selection(false);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                    let ids: Vec<ComponentId> = self
                        .selection
                        .ids()
                        .iter()
                        .copied()
                        .filter(|id| *id != self.doc.root.id)
                        .collect();
                    if !ids.is_empty() {
                        for id in ids {
                            self.history
                                .execute(Box::new(RemoveComponentCommand::new(id)), &mut self.doc);
                        }
                        self.selection.deselect();
                        self.message = "Componentes removidos — Ctrl+Z desfaz.".into();
                    }
                }
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
                self.save_shortcut();
            }
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::G)) {
                self.generate_project();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
                self.toggle_code();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
                self.validar_app();
            }
            let f5 = ctx.input(|i| i.key_pressed(egui::Key::F5).then_some(i.modifiers.ctrl));
            if let Some(ctrl) = f5 {
                if ctrl {
                    self.stop_project();
                } else {
                    self.run_project();
                }
            }
        }
    }
}
