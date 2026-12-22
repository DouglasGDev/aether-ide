//! O painel Fontes de dados: a tabela, o conector e os registros.

use crate::*;

impl AetherIde {
    /// As ligações do projeto inteiro, marcando as que ficaram sem fonte ou coluna.
    pub(crate) fn bind_rows(&self) -> Vec<BindRow> {
        let mut out = Vec::new();
        for (screen, doc) in self.project_docs() {
            for flow in aether_core::data_binds(&doc) {
                let quebrado = self
                    .project
                    .fonte(&flow.bind.fonte)
                    .is_none_or(|fonte| fonte.field_index(&flow.bind.campo).is_none());
                out.push(BindRow {
                    screen: screen.clone(),
                    flow,
                    quebrado,
                });
            }
        }
        out
    }

    /// Todo gesto no painel Dados vale um desfazer e pede o inspetor atualizado.
    pub(crate) fn touch_fontes(&mut self) {
        self.data_undo = Some(FontesUndo {
            sources: self.project.sources.clone(),
            binds: Vec::new(),
        });
        self.fontes_dirty = true;
        self.data_refresh = 0;
        self.data_edit = None;
        self.data_edit_row.clear();
    }

    pub(crate) fn desfazer_fontes(&mut self) {
        let Some(undo) = self.data_undo.take() else {
            return;
        };
        self.project.sources = undo.sources;
        for (screen, id, antes) in undo.binds {
            let raiz = if screen == self.screen_active {
                Some(&mut self.doc.root)
            } else {
                self.stored
                    .get_mut(&screen)
                    .map(|estado| &mut estado.doc.root)
            };
            if let Some(node) = raiz.and_then(|raiz| raiz.find_mut(id)) {
                node.data_bind = antes;
            }
        }
        self.fontes_dirty = true;
        self.data_refresh = 0;
        self.data_edit = None;
        self.data_edit_row.clear();
        self.message = "Último gesto no painel Dados desfeito — salve com Ctrl+S.".into();
    }

    /// Traz para o bolso a tela que ainda só existe em arquivo: sem ela o painel
    /// religaria metade das ligações do projeto.
    pub(crate) fn ensure_stored(&mut self, nome: &str) {
        if nome == self.screen_active || self.stored.contains_key(nome) {
            return;
        }
        let caminho = self.screen_path(nome);
        let mut doc = load_document(Path::new(&caminho))
            .ok()
            .unwrap_or_else(|| DesignDocument::new(nome));
        doc.name = nome.to_string();
        let saved = doc.to_ron().unwrap_or_default();
        self.stored.insert(
            nome.to_string(),
            ScreenState {
                doc,
                saved,
                history: CommandHistory::new(),
                file_path: caminho,
                handlers: None,
                handlers_dirty: false,
            },
        );
    }

    /// Aplica a mudança de esquema nas telas abertas e nas guardadas em arquivo,
    /// guardando o antes de cada ligação para o desfazer do painel.
    pub(crate) fn religar(&mut self, op: &Religar) -> usize {
        let telas: Vec<String> = self
            .project
            .screens
            .iter()
            .map(|tela| tela.name.clone())
            .collect();
        for nome in telas {
            self.ensure_stored(&nome);
        }
        let mut tocados = 0;
        let ativa = self.screen_active.clone();
        let mut antes = Vec::new();
        religar_arvore(&mut self.doc.root, op, &mut tocados, &mut antes);
        if let Some(undo) = self.data_undo.as_mut() {
            undo.binds
                .extend(antes.into_iter().map(|(id, b)| (ativa.clone(), id, b)));
        }
        for nome in self.stored.keys().cloned().collect::<Vec<_>>() {
            let mut antes = Vec::new();
            if let Some(estado) = self.stored.get_mut(&nome) {
                religar_arvore(&mut estado.doc.root, op, &mut tocados, &mut antes);
            }
            if let Some(undo) = self.data_undo.as_mut() {
                undo.binds
                    .extend(antes.into_iter().map(|(id, b)| (nome.clone(), id, b)));
            }
        }
        tocados
    }

    pub(crate) fn nova_fonte(&mut self, base: &str) {
        let raiz = base.trim();
        let raiz = if raiz.is_empty() { "fonte" } else { raiz };
        let nome = self.project.next_source_name(raiz);
        self.touch_fontes();
        self.project
            .sources
            .push(DataSource::new(&nome).with_field("id", FieldType::Inteiro));
        self.data_selected = Some(nome.clone());
        self.data_rename = nome.clone();
        self.message = format!("Fonte {nome} criada com a coluna id.");
    }

    pub(crate) fn renomear_fonte(&mut self, de: &str, para: &str) {
        let para = aether_core::snake_ident(para);
        if para.is_empty() {
            self.message = "Dê um nome para a fonte.".into();
            return;
        }
        if para == de {
            return;
        }
        if self.project.fonte(&para).is_some() {
            self.message = format!("Já existe a fonte {para}.");
            return;
        }
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.nome = para.clone();
        }
        let tocados = self.religar(&Religar::Fonte {
            de: de.to_string(),
            para: para.clone(),
        });
        self.data_selected = Some(para.clone());
        self.data_rename = para.clone();
        self.message = format!("Fonte {de} virou {para} · {tocados} ligações religadas.");
    }

    pub(crate) fn excluir_fonte(&mut self, nome: &str) {
        self.touch_fontes();
        self.project.sources.retain(|fonte| fonte.nome != nome);
        let tocados = self.religar(&Religar::SoltarFonte {
            de: nome.to_string(),
        });
        self.data_selected = self.project.sources.first().map(|fonte| fonte.nome.clone());
        self.data_rename = self.data_selected.clone().unwrap_or_default();
        self.message = format!("Fonte {nome} excluída · {tocados} ligações desfeitas.");
    }

    /// Importa o CSV do usuário para a fonte escolhida: o cabeçalho dá as colunas e
    /// os valores dão os tipos. A cópia de trabalho fica no manifesto.
    pub(crate) fn importar_csv(&mut self, nome: &str, caminho: &str) {
        let texto = match std::fs::read_to_string(caminho) {
            Ok(texto) => texto,
            Err(error) => {
                self.message = format!("Não foi possível ler o CSV: {error}");
                return;
            }
        };
        let mut fonte = match DataSource::from_csv(nome, &texto) {
            Ok(fonte) => fonte,
            Err(error) => {
                self.message = format!("CSV inválido: {error}");
                return;
            }
        };
        fonte.nome = nome.to_string();
        fonte.origem = Some(format!("csv:{}", caminho.trim()));
        let (colunas, linhas) = (fonte.campos.len(), fonte.linhas.len());
        self.touch_fontes();
        if let Some(alvo) = self.project.fonte_mut(nome) {
            alvo.campos = fonte.campos;
            alvo.linhas = fonte.linhas;
            alvo.origem = fonte.origem;
        }
        self.message =
            format!("{nome}: {colunas} colunas e {linhas} linhas importadas · salve com Ctrl+S");
    }

    /// Grava a origem como conector na fonte. A validação é a do core — o mesmo
    /// texto que o relatório F6 dá — e no manifesto entra a forma canônica.
    pub(crate) fn ligar_conector(&mut self, nome: &str, origem: &str) {
        let texto = origem.trim().to_string();
        let plano = match aether_core::Conector::analisar(&texto) {
            Ok(plano) => plano,
            Err(error) => {
                self.data_feed = Some((false, error.to_string()));
                return;
            }
        };
        if self.project.fonte(nome).is_none() {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        }
        let (gravar, aviso) = match &plano {
            Some(plano) => (
                plano.escrever(),
                format!(
                    "conector {} ligado em {nome} — \"buscar linhas\" traz o esquema e as linhas",
                    plano.rotulo()
                ),
            ),
            None if texto.is_empty() => (
                String::new(),
                "origem limpa: a fonte volta a viver só no manifesto".to_string(),
            ),
            None => (
                texto.clone(),
                format!("\"{texto}\" não é um conector — fica como nota de exibição"),
            ),
        };
        self.touch_fontes();
        let alvo = self
            .project
            .fonte_mut(nome)
            .expect("a fonte foi conferida acima");
        alvo.origem = if gravar.is_empty() {
            None
        } else {
            Some(gravar.clone())
        };
        self.data_origem = gravar;
        self.data_feed = Some((true, aviso));
    }

    /// Por que a origem pode não abrir agora, em uma frase: o arquivo sumiu do disco
    /// ou a variável de ambiente do token não está definida. É aviso, não erro: as
    /// linhas do manifesto salvam o app, e o `para_o_app` do codegen continua
    /// apontando para o mesmo lugar.
    pub(crate) fn conector_aviso(&self, nome: &str) -> Option<String> {
        let plano = self.project.fonte(nome)?.conector().ok().flatten()?;
        let aberto = match plano.expandido() {
            Ok(aberto) => aberto,
            Err(erro) => return Some(erro.to_string()),
        };
        let arquivo = aberto.arquivo()?;
        (!self.project_folder().join(arquivo).is_file())
            .then(|| format!("{arquivo} não está no disco"))
    }

    /// Abre o conector agora: esquema e linhas da origem entram no desenho, com
    /// desfazer. Se a origem não abre, nada é apagado e o erro aparece por extenso.
    pub(crate) fn buscar_linhas(&mut self, nome: &str) {
        let Some(origem) = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.origem.clone())
        else {
            self.data_feed = Some((false, "escreva a origem antes de buscar".into()));
            return;
        };
        let base = self.project_folder();
        match aether_data::fonte(nome, &origem, &base) {
            Ok(dados) => {
                let (colunas, linhas) = (dados.campos.len(), dados.linhas.len());
                if self.project.fonte(nome).is_none() {
                    self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
                    return;
                }
                self.touch_fontes();
                let alvo = self
                    .project
                    .fonte_mut(nome)
                    .expect("a fonte foi conferida acima");
                alvo.campos = dados.campos;
                alvo.linhas = dados.linhas;
                self.data_feed = Some((
                    true,
                    format!("{colunas} colunas · {linhas} linhas de {origem}"),
                ));
                self.message = format!(
                    "{nome}: {colunas} colunas e {linhas} linhas do conector · Ctrl+S salva"
                );
            }
            Err(error) => {
                self.data_feed = Some((false, error));
                self.message = format!("{nome}: a origem não abriu — o desenho ficou como estava");
            }
        }
    }

    pub(crate) fn exportar_csv(&mut self, nome: &str, caminho: &str) {
        let Some(texto) = self.project.fonte(nome).map(DataSource::para_csv) else {
            self.message = "Escolha a fonte antes de exportar.".into();
            return;
        };
        self.message = match std::fs::write(caminho, texto) {
            Ok(()) => format!("{nome} exportado para {caminho}"),
            Err(error) => format!("Não foi possível escrever o CSV: {error}"),
        };
    }

    pub(crate) fn add_coluna(&mut self, de: &str, nome: &str, tipo: FieldType) {
        let coluna = aether_core::snake_ident(nome);
        if coluna.is_empty() {
            self.message = "A coluna precisa de um nome.".into();
            return;
        }
        if self
            .project
            .fonte(de)
            .is_some_and(|fonte| fonte.field_index(&coluna).is_some())
        {
            self.message = format!("{de} já tem a coluna {coluna}.");
            return;
        }
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.campos.push(DataField {
                nome: coluna.clone(),
                tipo,
            });
            for linha in fonte.linhas.iter_mut() {
                linha.push(DataValue::Vazio);
            }
        }
        self.data_col_nome.clear();
        self.message = format!("{de}.{coluna} adicionada.");
    }

    pub(crate) fn drop_coluna(&mut self, de: &str, campo: &str) {
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de)
            && let Some(indice) = fonte.field_index(campo)
        {
            fonte.campos.remove(indice);
            for linha in fonte.linhas.iter_mut() {
                if indice < linha.len() {
                    linha.remove(indice);
                }
            }
        }
        let tocados = self.religar(&Religar::SoltarColuna {
            fonte: de.to_string(),
            campo: campo.to_string(),
        });
        self.message = format!("Coluna {campo} de {de} removida · {tocados} ligações desfeitas.");
    }

    /// Registro novo em branco, como o `Append` do Delphi: o usuário digita na grade
    /// e o manifesto guarda.
    pub(crate) fn acrescentar_linha(&mut self, de: &str) {
        let Some(indice) = self.project.fonte(de).map(|fonte| fonte.linhas.len()) else {
            return;
        };
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de) {
            fonte.push_bruto(&[]);
        }
        self.editar_linha(de, indice);
    }

    pub(crate) fn editar_linha(&mut self, de: &str, indice: usize) {
        let Some(row) = self
            .project
            .fonte(de)
            .filter(|fonte| indice < fonte.linhas.len())
            .map(|fonte| {
                fonte.linhas.get(indice).map_or_else(Vec::new, |l| {
                    l.iter().map(DataValue::texto_exibicao).collect()
                })
            })
        else {
            return;
        };
        self.data_edit = Some((de.to_string(), indice));
        self.data_edit_row = row;
    }

    /// Grava o texto digitado pelo tipo de cada coluna — a mesma regra da importação.
    pub(crate) fn aplicar_linha(&mut self) {
        let Some((fonte, indice)) = self.data_edit.clone() else {
            return;
        };
        let Some(tipos) = self
            .project
            .fonte(&fonte)
            .map(|f| f.campos.iter().map(|c| c.tipo).collect::<Vec<_>>())
        else {
            return;
        };
        let valores = std::mem::take(&mut self.data_edit_row);
        let linha: Vec<DataValue> = tipos
            .iter()
            .enumerate()
            .map(|(i, tipo)| {
                valores
                    .get(i)
                    .map_or(DataValue::Vazio, |v| DataValue::analisar(*tipo, v))
            })
            .collect();
        let total = self
            .project
            .fonte(&fonte)
            .map_or(0, |f| f.linhas.len().max(indice + 1));
        self.touch_fontes();
        if let Some(f) = self.project.fonte_mut(&fonte)
            && let Some(alvo) = f.linhas.get_mut(indice)
        {
            *alvo = linha;
        }
        self.message = format!(
            "Linha {}/{} de {fonte} gravada no projeto.",
            indice + 1,
            total
        );
    }

    pub(crate) fn drop_linha(&mut self, de: &str, indice: usize) {
        self.touch_fontes();
        if let Some(fonte) = self.project.fonte_mut(de)
            && indice < fonte.linhas.len()
        {
            fonte.linhas.remove(indice);
        }
        if self
            .data_edit
            .as_ref()
            .is_some_and(|(f, i)| f == de && *i >= indice)
        {
            self.data_edit = None;
            self.data_edit_row.clear();
        }
    }

    /// O painel Dados do projeto: as fontes que as telas ligam, o esquema, as linhas
    /// e o CSV que as alimenta — o `TClientDataSet` à vista, como no Delphi.
    pub(crate) fn show_data_window(&mut self, ctx: &egui::Context) {
        if !self.data_window {
            return;
        }
        if self.quadro >= self.data_refresh {
            self.data_refresh = self.quadro + 24;
            self.data_snapshot = self.bind_rows();
        }
        let nomes: Vec<String> = self
            .project
            .sources
            .iter()
            .map(|fonte| fonte.nome.clone())
            .collect();
        let selecionada = self
            .data_selected
            .clone()
            .filter(|nome| nomes.contains(nome))
            .or_else(|| nomes.first().cloned());
        // O campo de origem pertence à fonte escolhida: sem trocar o buffer junto,
        // ligar um conector escreveria na fonte anterior.
        if self.data_origem_de != selecionada.as_deref().unwrap_or_default() {
            self.data_origem_de = selecionada.clone().unwrap_or_default();
            self.data_origem = selecionada
                .as_ref()
                .and_then(|nome| self.project.fonte(nome))
                .and_then(|fonte| fonte.origem.clone())
                .unwrap_or_default();
            self.data_feed = None;
        }
        let resumo = selecionada
            .as_ref()
            .and_then(|nome| self.project.fonte(nome))
            .map(|fonte| FonteResumo {
                colunas: fonte
                    .campos
                    .iter()
                    .map(|c| (c.nome.clone(), c.tipo.rotulo().to_string()))
                    .collect(),
                linhas: fonte.linhas.len(),
                origem: fonte.origem.clone().unwrap_or_default(),
                grade: fonte
                    .linhas
                    .iter()
                    .take(GRADE_LIMITE)
                    .map(|l| l.iter().map(DataValue::texto_exibicao).collect())
                    .collect(),
            });
        let snapshot = self.data_snapshot.clone();
        let liga = |fonte: &str, campo: Option<&str>| -> usize {
            snapshot
                .iter()
                .filter(|linha| {
                    linha.flow.bind.fonte == fonte
                        && campo.is_none_or(|c| linha.flow.bind.campo == c)
                })
                .count()
        };
        let quebradas: Vec<BindRow> = self
            .data_snapshot
            .iter()
            .filter(|linha| linha.quebrado)
            .cloned()
            .collect();
        let mut aberto = true;
        let cabeca = self.project.name.clone();
        let ligacoes = self.data_snapshot.len();
        egui::Window::new("Fontes de dados")
            .id(egui::Id::new("data_window"))
            .default_size([880.0, 560.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                panel::panel_header(ui, &cabeca, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    panel::chip(
                        ui,
                        &panel::plural(nomes.len(), "fonte", "fontes"),
                        Tone::Neutral,
                    );
                    panel::chip(
                        ui,
                        &panel::plural(ligacoes, "ligação", "ligações"),
                        Tone::Neutral,
                    )
                    .on_hover_text("campos de componente apontando para uma fonte");
                    if !quebradas.is_empty() {
                        panel::chip(ui, &quebradas.len().to_string(), Tone::Bad)
                            .on_hover_text("ligações sem fonte ou coluna no projeto");
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        panel::group(ui, "Fontes do projeto", None, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(210.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for nome in &nomes {
                                        let sel = selecionada.as_deref() == Some(nome.as_str());
                                        let resumo = self.project.fonte(nome).map(|fonte| {
                                            format!(
                                                "{} colunas · {} registros · {} ligações",
                                                fonte.campos.len(),
                                                fonte.linhas.len(),
                                                liga(nome, None)
                                            )
                                        });
                                        let resposta = match resumo {
                                            Some(texto) => ui
                                                .selectable_label(
                                                    sel,
                                                    RichText::new(nome).monospace(),
                                                )
                                                .on_hover_text(texto),
                                            None => ui
                                                .selectable_label(sel, RichText::new(nome).monospace()),
                                        };
                                        if resposta.clicked() {
                                            self.data_selected = Some(nome.clone());
                                            self.data_rename = nome.clone();
                                            self.data_edit = None;
                                            self.data_edit_row.clear();
                                        }
                                    }
                                });
                            if nomes.is_empty() {
                                panel::empty_state(
                                    ui,
                                    "Nenhuma fonte — crie uma e importe o CSV.",
                                );
                            }
                        });
                        panel::group(
                            ui,
                            "Nova fonte",
                            Some("nasce com a coluna id; o resto vem do CSV"),
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.data_new)
                                            .desired_width(120.0)
                                            .hint_text("pedido"),
                                    );
                                    if ui.small_button("criar").clicked() {
                                        let base = self.data_new.clone();
                                        self.nova_fonte(&base);
                                        self.data_new.clear();
                                    }
                                });
                            },
                        );
                        panel::group(
                            ui,
                            "CSV",
                            Some("o cabeçalho dá as colunas e os valores dão os tipos"),
                            |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.data_csv)
                                        .desired_width(220.0)
                                        .hint_text("dados/pedidos.csv"),
                                );
                                let tem =
                                    selecionada.is_some() && !self.data_csv.trim().is_empty();
                                ui.add_enabled_ui(tem, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .small_button("importar")
                                            .on_hover_text("Troca as colunas e os registros da fonte")
                                            .clicked()
                                        {
                                            let nome = selecionada.clone().unwrap_or_default();
                                            let caminho = self.data_csv.trim().to_string();
                                            self.importar_csv(&nome, &caminho);
                                        }
                                        if ui
                                            .small_button("exportar")
                                            .on_hover_text("Escreve a fonte como CSV no caminho acima")
                                            .clicked()
                                        {
                                            let nome = selecionada.clone().unwrap_or_default();
                                            let caminho = self.data_csv.trim().to_string();
                                            self.exportar_csv(&nome, &caminho);
                                        }
                                    });
                                });
                            },
                        );
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let (Some(resumo), Some(nome_sel)) = (resumo.clone(), selecionada.clone())
                        else {
                            panel::empty_state(ui, "Escolha ou crie uma fonte à esquerda.");
                            return;
                        };
                        panel::panel_header(ui, &nome_sel, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            panel::chip(
                                ui,
                                &panel::plural(resumo.linhas, "registro", "registros"),
                                Tone::Neutral,
                            );
                            panel::chip(
                                ui,
                                &panel::plural(resumo.colunas.len(), "coluna", "colunas"),
                                Tone::Neutral,
                            );
                            if resumo.colunas.is_empty() {
                                panel::chip(ui, "vazia", Tone::Bad)
                                    .on_hover_text("o app não compila com fonte sem coluna");
                            }
                            if ui
                                .small_button("excluir")
                                .on_hover_text("Desliga quem aponta para ela antes de apagar.")
                                .clicked()
                            {
                                self.excluir_fonte(&nome_sel);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_rename)
                                    .desired_width(110.0)
                                    .hint_text("novo nome"),
                            );
                            if ui
                                .small_button("renomear")
                                .on_hover_text("Troca o nome em tudo que aponta para a fonte.")
                                .clicked()
                            {
                                let para = self.data_rename.clone();
                                self.renomear_fonte(&nome_sel, &para);
                            }
                        });
                        panel::group(
                            ui,
                            "Conector externo",
                            Some(
                                "csv:dados.csv · sqlite:loja.db#pedidos · \
                                 https://api/x#data.itens — no REST, ?page=*P* anda sozinho e \
                                 {Authorization: Bearer %TOKEN%} autentica. O token fica escrito \
                                 como %VAR%: o IDE expande na hora de abrir, nunca ao gravar.",
                            ),
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.data_origem)
                                            .desired_width(320.0)
                                            .hint_text("sqlite:loja.db#clientes"),
                                    );
                                    if ui.small_button("ligar").clicked() {
                                        let origem = self.data_origem.clone();
                                        self.ligar_conector(&nome_sel, &origem);
                                    }
                                    let vivo = aether_core::Conector::analisar(&self.data_origem)
                                        .ok()
                                        .flatten()
                                        .is_some();
                                    ui.add_enabled_ui(vivo, |ui| {
                                        if ui
                                            .small_button("buscar linhas")
                                            .on_hover_text(
                                                "Abre a origem agora e troca o esquema e as linhas \
                                                 do desenho. O que estava lá volta no desfazer.",
                                            )
                                            .clicked()
                                        {
                                            self.buscar_linhas(&nome_sel);
                                        }
                                    });
                                });
                                if let Some((ok, texto)) = self.data_feed.clone() {
                                    ui.label(
                                        RichText::new(texto)
                                            .size(11.0)
                                            .color(if ok { ACCENT } else { egui::Color32::DARK_RED }),
                                    );
                                } else if !resumo.origem.is_empty() {
                                    let nota = aether_core::Conector::analisar(&resumo.origem)
                                        .ok()
                                        .flatten()
                                        .map(|plano| plano.rotulo().to_string())
                                        .unwrap_or_else(|| "nota".to_string());
                                    ui.horizontal(|ui| {
                                        panel::chip(ui, &nota, Tone::Accent);
                                        ui.label(
                                            RichText::new(panel::compacta(&resumo.origem, 46))
                                                .monospace()
                                                .size(11.0)
                                                .color(TEXT),
                                        );
                                        if let Some(motivo) = self.conector_aviso(&nome_sel) {
                                            panel::chip(ui, "aviso", Tone::Warn)
                                                .on_hover_text(motivo);
                                        }
                                    });
                                }
                            },
                        );
                        panel::group(ui, "Colunas", None, |ui| {
                            for (coluna, tipo) in &resumo.colunas {
                                let quantas = liga(&nome_sel, Some(coluna));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(coluna)
                                            .monospace()
                                            .size(11.5)
                                            .color(TEXT),
                                    );
                                    ui.label(RichText::new(tipo).size(10.5).color(MUTED));
                                    if quantas > 0 {
                                        panel::chip(
                                            ui,
                                            &panel::plural(quantas, "ligação", "ligações"),
                                            Tone::Accent,
                                        );
                                    }
                                    if ui.small_button("remover").clicked() {
                                        self.drop_coluna(&nome_sel, coluna);
                                    }
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.data_col_nome)
                                        .desired_width(90.0)
                                        .hint_text("coluna"),
                                );
                                egui::ComboBox::from_id_salt("data_col_tipo")
                                    .selected_text(self.data_col_tipo.rotulo())
                                    .show_ui(ui, |ui| {
                                        for tipo in [
                                            FieldType::Texto,
                                            FieldType::Inteiro,
                                            FieldType::Decimal,
                                            FieldType::Data,
                                            FieldType::Logico,
                                        ] {
                                            ui.selectable_value(
                                                &mut self.data_col_tipo,
                                                tipo,
                                                tipo.rotulo(),
                                            );
                                        }
                                    });
                                if ui.small_button("adicionar").clicked() {
                                    let nome = self.data_col_nome.clone();
                                    let tipo = self.data_col_tipo;
                                    self.add_coluna(&nome_sel, &nome, tipo);
                                }
                            });
                        });
                        panel::group(
                            ui,
                            "Registros",
                            Some(&format!(
                                "a grade mostra os primeiros {GRADE_LIMITE}; o resto fica no arquivo"
                            )),
                            |ui| {
                                if ui
                                    .small_button("acrescentar linha")
                                    .on_hover_text("Registro em branco no fim, como o Append.")
                                    .clicked()
                                {
                                    self.acrescentar_linha(&nome_sel);
                                }
                            },
                        );
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (i, linha) in resumo.grade.iter().enumerate() {
                                    let editando = self
                                        .data_edit
                                        .as_ref()
                                        .is_some_and(|(f, idx)| *idx == i && f == &nome_sel);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:>3}", i + 1))
                                                .monospace()
                                                .size(10.5)
                                                .color(MUTED),
                                        );
                                        if editando {
                                            for celula in self.data_edit_row.iter_mut() {
                                                ui.add(
                                                    egui::TextEdit::singleline(celula)
                                                        .desired_width(90.0)
                                                        .char_limit(120),
                                                );
                                            }
                                            if ui.small_button("ok").clicked() {
                                                self.aplicar_linha();
                                            }
                                            if ui.small_button("cancelar").clicked() {
                                                self.data_edit = None;
                                                self.data_edit_row.clear();
                                            }
                                        } else {
                                            for celula in linha {
                                                ui.label(
                                                    RichText::new(if celula.is_empty() {
                                                        "—"
                                                    } else {
                                                        celula.as_str()
                                                    })
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(TEXT),
                                                );
                                            }
                                            if ui.small_button("editar").clicked() {
                                                self.editar_linha(&nome_sel, i);
                                            }
                                            if ui.small_button("apagar").clicked() {
                                                self.drop_linha(&nome_sel, i);
                                            }
                                        }
                                    });
                                }
                            });
                        if resumo.linhas > resumo.grade.len() {
                            panel::chip(
                                ui,
                                &format!("+{}", resumo.linhas - resumo.grade.len()),
                                Tone::Neutral,
                            )
                            .on_hover_text(format!(
                                "{} registros fora da grade de {} linhas",
                                resumo.linhas - resumo.grade.len(),
                                resumo.grade.len()
                            ));
                        }
                    });
                });
                if !quebradas.is_empty() {
                    panel::group(
                        ui,
                        "Ligações quebradas",
                        Some("bater na linha seleciona o componente na tela"),
                        |ui| {
                            for linha in &quebradas {
                                let alvo = linha.flow.component.clone();
                                let texto = format!(
                                    "{} → {}.{}",
                                    if alvo.is_empty() {
                                        "componente sem nome"
                                    } else {
                                        &alvo
                                    },
                                    linha.flow.bind.fonte,
                                    linha.flow.bind.campo
                                );
                                if ui
                                    .selectable_label(false, RichText::new(texto).size(11.0))
                                    .on_hover_text(&linha.screen)
                                    .clicked()
                                {
                                    self.select_by_name(&alvo);
                                }
                            }
                        },
                    );
                }
                panel::footer(ui, |ui| {
                    ui.add_enabled_ui(self.data_undo.is_some(), |ui| {
                        if ui
                            .button("Desfazer o último gesto")
                            .on_hover_text("Volta as fontes do projeto ao estado de antes.")
                            .clicked()
                        {
                            self.desfazer_fontes();
                        }
                    });
                });
            });
        self.data_window = aberto;
    }
}
