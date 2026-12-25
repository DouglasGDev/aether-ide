//! O buscador de ações: que função cada evento chama, onde ela está no
//! `handlers.rs`, e como criá-la ou renomeá-la sem perder o corpo escrito.
//!
//! A janela responde as três perguntas que o desenho sozinho não responde: "o que
//! este botão faz", "como cheguei nesta função" e "por que nada rodou". O índice é o
//! [`aether_codegen::Indice`] — o mesmo cruzamento de desenho com arquivo que a
//! auditoria lê, então as duas casas nunca discordam.

use crate::*;

/// O recorte que a janela mostra.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FiltroAcao {
    Todas,
    Tortas,
    Batizadas,
    Derivadas,
}

/// A ação escolhida no criador de funções. O nome digitado mora em `acoes_nome`.
#[derive(Clone)]
pub(crate) struct CriandoAcao {
    tela: String,
    id: ComponentId,
    componente: String,
    evento: String,
    /// O corpo que estava solto no vínculo, quando a criação vem de lá: entra na
    /// função nova em vez de virar um stub.
    codigo: Option<String>,
}

/// Se a linha passa no que o autor digitou. A busca uma coisa só e atravessa tela, botão,
/// evento, função, destino, defeito e — desde a fase 44 — o que o corpo da função faz no
/// arquivo. É o que falta para achar a linha sem contar grupos a olho e sem lembrar o nome.
fn bate(
    acao: &aether_codegen::Acao,
    defeito: Option<&str>,
    busca: &str,
    achados: &[aether_codegen::Achado],
) -> bool {
    if busca.trim().is_empty() {
        return true;
    }
    let alvo = busca.trim().to_lowercase();
    let texto = format!(
        "{} {} {}",
        acao.origem(),
        acao.resumo(),
        defeito.unwrap_or_default()
    )
    .to_lowercase();
    texto.contains(&alvo) || achados.iter().any(|a| a.funcao == acao.funcao)
}

fn passa(acao: &aether_codegen::Acao, filtro: FiltroAcao, idx: &aether_codegen::Indice) -> bool {
    match filtro {
        FiltroAcao::Todas => true,
        FiltroAcao::Batizadas => acao.batizada,
        FiltroAcao::Derivadas => !acao.batizada,
        FiltroAcao::Tortas => idx.defeito(acao).is_some(),
    }
}

/// O que cada linha da aba Eventos do inspetor deve escrever como função. Vem da mesma
/// conta do índice — o inspetor não conhece o `ui.rs`, então é daqui que ele aprende o nome
/// que a geração vai usar, inclusive nos eventos que ninguém vinculou.
pub(crate) fn nomes_para_inspetor(
    doc: &DesignDocument,
    escritas: &std::collections::HashSet<String>,
) -> Vec<aether_inspector::NomeEvento> {
    aether_codegen::eventos_nominados(doc)
        .into_iter()
        .map(|nome| aether_inspector::NomeEvento {
            id: nome.id,
            evento: nome.evento,
            herdada: !nome.batizada && escritas.contains(&nome.funcao),
            funcao: nome.funcao,
            batizada: nome.batizada,
            mudo: nome.mudo,
        })
        .collect()
}

impl AetherIde {
    /// O texto do `handlers.rs` que o índice lê: o buffer em edição manda, senão o
    /// disco, senão o esqueleto que a geração escreveria agora.
    pub(crate) fn handlers_texto(&self) -> String {
        if let Some(buffer) = &self.handlers_buffer
            && !buffer.trim().is_empty()
        {
            return buffer.clone();
        }
        let caminho = self.app_dir().join("src").join("handlers.rs");
        std::fs::read_to_string(&caminho).unwrap_or_else(|_| self.project_handlers_source())
    }

    /// Relê o desenho e o arquivo, cruza os dois e guarda o índice da janela.
    pub(crate) fn rebuild_acoes(&mut self) {
        let fonte = self.handlers_texto();
        self.acoes_indice = if self.shared_project() {
            let docs = self.project_docs();
            let telas: Vec<aether_codegen::ProjectScreen> = docs
                .iter()
                .map(|(nome, doc)| (nome.as_str(), doc))
                .collect();
            aether_codegen::indice_do_projeto(&telas, &fonte)
        } else {
            aether_codegen::indice(&self.doc, &fonte)
        };
        self.acoes_corpo_busca = self.acoes_busca.clone();
        self.acoes_corpo = aether_codegen::busca_no_corpo(&fonte, &self.acoes_corpo_busca);
    }

    /// F12 do índice: o editor de código na função dita, com o buffer que já está
    /// em edição preservado.
    pub(crate) fn abre_funcao(&mut self, nome: &str) {
        self.flush_inspector();
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        self.jump_fn = Some(nome.to_string());
        self.jump_linha = None;
        self.code_window = true;
    }

    /// O clique no eco da busca: o editor desce até a linha dita do arquivo, não até a
    /// declaração da função. É a linha onde a palavra foi escrita que interessa aqui.
    pub(crate) fn abre_linha(&mut self, linha: usize) {
        self.flush_inspector();
        self.code_tab = CodeTab::Handlers;
        self.load_handlers();
        self.jump_linha = Some(linha);
        self.code_window = true;
    }

    /// A pergunta "que função este evento chama?" responde-se no desenho, não no
    /// arquivo: abre a tela se preciso e selectiona o componente.
    pub(crate) fn acoes_ir_desenho(&mut self, acao: &aether_codegen::Acao) {
        if acao.tela != self.screen_active {
            if !self.project.contains(&acao.tela) {
                self.message = format!("A tela {} não está mais no projeto.", acao.tela);
                return;
            }
            self.switch_screen(&acao.tela);
        }
        if self.doc.root.find(acao.id).is_none() {
            self.message = format!("O componente de {} não existe mais.", acao.origem());
            return;
        }
        self.selection.select(acao.id);
        self.message = format!(
            "{} selecionado — aba Eventos do inspetor mostra o vínculo.",
            acao.origem()
        );
    }

    /// Os vínculos que precisam de nome fixado: nome derivado do desenho com corpo escrito
    /// atrás dele no `handlers.rs`. Perder um stub vazio não custa nada; perder o que o
    /// autor digitou custa.
    fn amarres_a_fixar(&self) -> Vec<(ComponentId, String, String)> {
        aether_codegen::congelar_nomes(&self.doc, &self.handlers_texto())
    }

    /// Fixa no próprio rascunho do inspetor o nome da função daquele componente. O rascunho
    /// nasceu antes da fixação: sem isto o passo que escreve a etiqueta nova pinta por cima
    /// do vínculo recém-criado e o corpo do autor fica órfão do mesmo jeito.
    pub(crate) fn fixar_nomes_no_rascunho(&mut self, rascunho: &mut ComponentNode) -> usize {
        let meus: Vec<(ComponentId, String, String)> = self
            .amarres_a_fixar()
            .into_iter()
            .filter(|(id, _, _)| *id == rascunho.id)
            .collect();
        let mut feitos = 0;
        for (id, evento, nome) in &meus {
            if amarrar(rascunho, *id, evento, nome) {
                feitos += 1;
            }
        }
        feitos
    }

    /// O fim do órfão silencioso: antes de um nome de componente mudar, todo vínculo que
    /// ainda depende do nome derivado **e já tem corpo escrito** vira `CallFunction`
    /// explícito. Depois disso renomear o botão troca a etiqueta do desenho, não a
    /// função do autor — quantas fixações foram feitas é o que a linha devolve.
    pub(crate) fn congelar_acoes(&mut self) -> usize {
        let mudancas = self.amarres_a_fixar();
        if mudancas.is_empty() {
            return 0;
        }
        let mut partes: Vec<Box<dyn Command>> = Vec::new();
        for (id, evento, nome) in &mudancas {
            let Some(node) = self.doc.root.find(*id).cloned() else {
                continue;
            };
            let mut updated = node;
            if amarrar(&mut updated, *id, evento, nome) {
                partes.push(Box::new(UpdateComponentCommand::new(updated)));
            }
        }
        let feitos = partes.len();
        if feitos > 0 {
            self.history.execute(
                Box::new(CompositeCommand::new(
                    "Fixar o nome das funções escritas",
                    partes,
                )),
                &mut self.doc,
            );
            self.message =
                format!("{feitos} vínculo(s) fixados no nome da função antes da renomeação.");
        }
        feitos
    }

    /// Abre o formulário do criador sobre a ação, com o nome já sugerido: o batizado
    /// que está sem função, ou o `snake_case` do componente quando o nome ainda é
    /// derivado.
    fn abre_criador(&mut self, acao: &aether_codegen::Acao) {
        let tomadas: Vec<String> = self
            .acoes_indice
            .funcoes
            .iter()
            .map(|f| f.nome.clone())
            .collect();
        self.acoes_nome = if acao.batizada {
            acao.funcao.clone()
        } else {
            aether_codegen::sugestao(&acao.componente, &acao.evento, &tomadas)
        };
        self.acoes_renomeando = None;
        self.acoes_criando = Some(CriandoAcao {
            tela: acao.tela.clone(),
            id: acao.id,
            componente: acao.componente.clone(),
            evento: acao.evento.clone(),
            codigo: acao.codigo_solto.clone(),
        });
    }

    /// Abre o renomeador sobre uma função: o nome atual volta como sugestão e o
    /// formulário aparece na própria linha.
    pub(crate) fn abre_renomeador(&mut self, nome: &str) {
        self.acoes_criando = None;
        self.acoes_renomeando = Some(nome.to_string());
        self.acoes_nome = nome.to_string();
    }

    /// O criador de funções: acrescenta a função no `handlers.rs` e amarra o vínculo
    /// nela. É o gesto que falta para a linha deixar de depender do nome do botão —
    /// quando o código solto vem junto, o corpo é aproveitado em vez de descartado.
    pub(crate) fn acoes_criar(&mut self, form: &CriandoAcao) {
        let pedido = self.acoes_nome.trim().to_string();
        let alvo = aether_codegen::snake_case(&pedido);
        if alvo.is_empty() {
            self.message = "A função precisa de um nome.".into();
            return;
        }
        let origem = format!("{} · {} [{}]", form.tela, form.componente, form.evento);
        let fonte = self.handlers_texto();
        if aether_codegen::funcoes_do_arquivo(&fonte)
            .iter()
            .any(|f| f.nome == alvo)
        {
            let amarrada = self.aponte_acao(&form.tela, form.id, &form.evento, &alvo);
            self.rebuild_acoes();
            self.acoes_criando = None;
            self.abre_funcao(&alvo);
            self.message = if amarrada {
                format!("A função «{alvo}» já existia — o vínculo foi amarrado nela.")
            } else {
                format!(
                    "A função «{alvo}» já existia. Abra a tela {} para amarrar o vínculo nela.",
                    form.tela
                )
            };
            return;
        }
        let corpo = match &form.codigo {
            Some(codigo) => corpo_de_codigo(&alvo, codigo, &origem),
            None => aether_codegen::funcao_nova(&alvo, std::slice::from_ref(&origem)),
        };
        self.handlers_buffer = Some(format!("{}{corpo}", fonte.trim_end_matches('\n')));
        self.handlers_dirty = true;
        let amarrada = self.aponte_acao(&form.tela, form.id, &form.evento, &alvo);
        self.rebuild_acoes();
        self.acoes_criando = None;
        self.abre_funcao(&alvo);
        self.message = if amarrada {
            format!("função {alvo} criada e amarrada em {origem}.")
        } else {
            format!(
                "função {alvo} criada. A tela {} não está aberta — vá até ela para amarrar o vínculo.",
                form.tela
            )
        };
    }

    /// Escreve `CallFunction(nome)` no vínculo da ação. A tela da frente passa pelo
    /// histórico dela; as guardadas na sessão pelo histórico do próprio form, para o
    /// Ctrl+Z continuar valendo quando o autor voltar àquela tela. `false` quando a
    /// tela só existe no arquivo — nesse caso o painel manda abrir a tela em vez de
    /// escrever por fora do undo.
    pub(crate) fn aponte_acao(
        &mut self,
        tela: &str,
        id: ComponentId,
        evento: &str,
        nome: &str,
    ) -> bool {
        if tela == self.screen_active {
            let Some(node) = self.doc.root.find(id).cloned() else {
                return false;
            };
            let mut updated = node;
            if !amarrar(&mut updated, id, evento, nome) {
                return true;
            }
            self.history.execute(
                Box::new(UpdateComponentCommand::new(updated)),
                &mut self.doc,
            );
            return true;
        }
        let Some(estado) = self.stored.get_mut(tela) else {
            return false;
        };
        let Some(node) = estado.doc.root.find(id).cloned() else {
            return false;
        };
        let mut updated = node;
        if !amarrar(&mut updated, id, evento, nome) {
            return true;
        }
        estado.history.execute(
            Box::new(UpdateComponentCommand::new(updated)),
            &mut estado.doc,
        );
        true
    }

    /// O renomeador: troca a declaração no arquivo e reponta cada vínculo que chamava
    /// o nome velho. Batizar um nome derivado passa por aqui também — é o gesto que faz
    /// a função acompanhar o autor em vez de ser reescrita quando alguém renomeia o
    /// botão.
    pub(crate) fn acoes_renomear(&mut self, de: &str) {
        let para = aether_codegen::snake_case(self.acoes_nome.trim());
        if para.is_empty() {
            self.message = "Diga o nome novo da função.".into();
            return;
        }
        if para == de {
            self.message = format!("A função já se chama {de}.");
            return;
        }
        // As ações que só tinham o nome derivado: sem isto, trocar a declaração no
        // arquivo deixaria o `ui.rs` chamando um nome que não existe mais.
        let derivadas: Vec<(String, ComponentId, String)> = self
            .acoes_indice
            .acoes
            .iter()
            .filter(|acao| !acao.batizada && acao.codigo_solto.is_none() && acao.funcao == de)
            .map(|acao| (acao.tela.clone(), acao.id, acao.evento.clone()))
            .collect();
        let fonte = self.handlers_texto();
        let irma = aether_codegen::chamadas_no_arquivo(&fonte, de).len();
        match aether_codegen::renomear_no_arquivo(&fonte, de, &para) {
            Err(error) => self.message = format!("Renomear não foi feita: {error}."),
            Ok(novo) => {
                self.handlers_buffer = Some(novo);
                self.handlers_dirty = true;
                let amarres = self.reponte_funcao(de, &para);
                let batizadas = self.aponte_funcao(&derivadas, &para);
                self.rebuild_acoes();
                self.acoes_renomeando = None;
                self.abre_funcao(&para);
                let corpo = if irma == 0 {
                    String::new()
                } else {
                    format!(", {irma} chamada(s) no arquivo")
                };
                self.message = format!(
                    "{de} → {para} no handlers.rs, {amarres} vínculo(s) repontado(s), {batizadas} batizada(s){corpo}."
                );
            }
        }
    }

    /// Amarra a lista de ações no nome dito. Devolve quantas ficaram apontando.
    fn aponte_funcao(&mut self, alvo: &[(String, ComponentId, String)], nome: &str) -> usize {
        let mut feitos = 0;
        for (tela, id, evento) in alvo {
            if self.aponte_acao(tela, *id, evento, nome) {
                feitos += 1;
            }
        }
        feitos
    }

    /// Troca o nome nos vínculos `CallFunction` que apontavam para a função velha.
    fn reponte_funcao(&mut self, de: &str, para: &str) -> usize {
        let mut amarres = 0;
        let rotulo = format!("Renomear função {de} → {para}");
        let partes = renomeia_vinculos(&self.doc, de, para)
            .into_iter()
            .map(|node| Box::new(UpdateComponentCommand::new(node)) as Box<dyn Command>)
            .collect::<Vec<_>>();
        amarres += partes.len();
        if !partes.is_empty() {
            self.history.execute(
                Box::new(CompositeCommand::new(&rotulo, partes)),
                &mut self.doc,
            );
        }
        let nomes: Vec<String> = self.stored.keys().cloned().collect();
        for tela in nomes {
            let Some(estado) = self.stored.get_mut(&tela) else {
                continue;
            };
            let partes = renomeia_vinculos(&estado.doc, de, para)
                .into_iter()
                .map(|node| Box::new(UpdateComponentCommand::new(node)) as Box<dyn Command>)
                .collect::<Vec<_>>();
            if partes.is_empty() {
                continue;
            }
            amarres += partes.len();
            estado.history.execute(
                Box::new(CompositeCommand::new(&rotulo, partes)),
                &mut estado.doc,
            );
        }
        amarres
    }

    /// A janela "Ações do app": busca, recorte, as ações por tela e as funções do
    /// arquivo com quem as chama.
    pub(crate) fn show_acoes_window(&mut self, ctx: &egui::Context) {
        if !self.acoes_window {
            return;
        }
        if self.quadro >= self.acoes_refresh {
            self.acoes_refresh = self.quadro + 24;
            self.rebuild_acoes();
        }
        if self.acoes_busca != self.acoes_corpo_busca {
            self.rebuild_acoes();
        }
        let idx = self.acoes_indice.clone();
        let (total, batizadas, tortas) = idx.contagem();
        let busca = self.acoes_busca.clone();
        let achados = self.acoes_corpo.clone();
        let filtro = self.acoes_filtro;
        let criando = self.acoes_criando.clone();
        let renomeando = self.acoes_renomeando.clone();
        let tela_atual = self.screen_active.clone();
        let mut aberto = true;
        egui::Window::new("Ações do app")
            .id(egui::Id::new("acoes_window"))
            .default_size([760.0, 520.0])
            .open(&mut aberto)
            .show(ctx, |ui| {
                panel::panel_header(ui, &self.project.name.clone(), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    panel::chip(ui, &panel::plural(total, "ação", "ações"), Tone::Neutral)
                        .on_hover_text("eventos do projeto ligados a uma função");
                    panel::chip(ui, &panel::plural(batizadas, "batizada", "batizadas"), Tone::Accent)
                        .on_hover_text(
                            "o vínculo guarda o nome da função: renomear o botão não solta ela",
                        );
                    if tortas > 0 {
                        panel::chip(
                            ui,
                            &panel::plural(tortas, "ação torta", "ações tortas"),
                            Tone::Bad,
                        )
                        .on_hover_text("nada roda, ou o corpo escrito está fora do caminho");
                    }
                    if !busca.trim().is_empty() && !achados.is_empty() {
                        panel::chip(
                            ui,
                            &panel::plural(achados.len(), "linha no corpo", "linhas no corpo"),
                            Tone::Accent,
                        )
                        .on_hover_text("a busca também foi dita dentro das funções do handlers.rs");
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [300.0, 24.0],
                        egui::TextEdit::singleline(&mut self.acoes_busca)
                            .hint_text("buscar tela, botão, evento, função, destino, o que o corpo faz…"),
                    );
                    if !self.acoes_busca.is_empty()
                        && ui.small_button("limpar").clicked()
                    {
                        self.acoes_busca.clear();
                    }
                    ui.separator();
                    for (rotulo, valor) in [
                        ("todas", FiltroAcao::Todas),
                        ("tortas", FiltroAcao::Tortas),
                        ("batizadas", FiltroAcao::Batizadas),
                        ("derivadas", FiltroAcao::Derivadas),
                    ] {
                        if ui
                            .selectable_label(self.acoes_filtro == valor, rotulo)
                            .on_hover_text(match valor {
                                FiltroAcao::Todas => "toda ação com função ou destino",
                                FiltroAcao::Tortas => "as que não rodariam como estão",
                                FiltroAcao::Batizadas => "o nome da função está no vínculo",
                                FiltroAcao::Derivadas => {
                                    "o nome saiu do nome do botão — renomear solta"
                                }
                            })
                            .clicked()
                        {
                            self.acoes_filtro = valor;
                        }
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("acoes_lista")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let vistos: Vec<String> = telas_do_indice(&idx);
                        let mostradas: Vec<String> = vistos
                            .iter()
                            .filter(|tela| {
                                idx.acoes.iter().any(|acao| {
                                    &acao.tela == *tela
                                        && passa(acao, filtro, &idx)
                                        && bate(acao, idx.defeito(acao), &busca, &achados)
                                })
                            })
                            .cloned()
                            .collect();
                        if mostradas.is_empty() {
                            panel::empty_state(
                                ui,
                                "nenhuma ação passa na busca — limpe o texto ou troque o recorte",
                            );
                        }
                        for tela in mostradas {
                            let aqui: Vec<&aether_codegen::Acao> = idx
                                .acoes
                                .iter()
                                .filter(|acao| {
                                    acao.tela == tela
                                        && passa(acao, filtro, &idx)
                                        && bate(acao, idx.defeito(acao), &busca, &achados)
                                })
                                .collect();
                            panel::section(
                                ui,
                                &tela,
                                Some(&panel::plural(aqui.len(), "ação", "ações")),
                            );
                            for acao in aqui {
                                let (existe, escrita) = idx.estado(acao);
                                let defeito = idx.defeito(acao);
                                let form_aberto = criando.as_ref().is_some_and(|c| {
                                    c.tela == acao.tela && c.id == acao.id && c.evento == acao.evento
                                });
                                panel::line_row(ui, form_aberto, |ui| {
                                    let tom = if defeito.is_some() {
                                        Tone::Bad
                                    } else if escrita {
                                        Tone::Accent
                                    } else {
                                        Tone::Neutral
                                    };
                                    ui.label(
                                        RichText::new(match (defeito.is_some(), escrita) {
                                            (true, _) => "!",
                                            (false, true) => "●",
                                            (false, false) => "○",
                                        })
                                        .size(12.0)
                                        .color(tom.cor()),
                                    );
                                    ui.label(
                                        RichText::new(panel::compacta(&acao.origem(), 40))
                                            .size(11.5)
                                            .color(TEXT),
                                    )
                                    .on_hover_text(
                                        "o componente é quem segura o vínculo — «no desenho» leva até ele",
                                    );
                                    ui.label(
                                        RichText::new(panel::compacta(&acao.resumo(), 44))
                                            .monospace()
                                            .size(11.0)
                                            .color(if acao.batizada { ACCENT } else { TEXT }),
                                    )
                                    .on_hover_text(acao.resumo());
                                    if let Some(f) = defeito {
                                        panel::chip(ui, "torta", Tone::Bad).on_hover_text(f);
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !form_aberto {
                                                if acao.codigo_solto.is_some() {
                                                    if ui
                                                        .small_button("virar função")
                                                        .on_hover_text(
                                                            "o corpo escrito vira a função e o vínculo passa a chamá-la",
                                                        )
                                                        .clicked()
                                                    {
                                                        self.abre_criador(acao);
                                                    }
                                                } else if !existe && acao.batizada {
                                                    if ui
                                                        .small_button(format!(
                                                            "criar {}",
                                                            acao.funcao
                                                        ))
                                                        .on_hover_text(
                                                            "o vínculo diz este nome, mas a função não está no handlers.rs",
                                                        )
                                                        .clicked()
                                                    {
                                                        self.abre_criador(acao);
                                                    }
                                                } else if !existe {
                                                    if ui
                                                        .small_button("gerar stub")
                                                        .on_hover_text(
                                                            "acrescenta o stub que a geração escreveria e amarra o vínculo nele",
                                                        )
                                                        .clicked()
                                                    {
                                                        self.gera_stub_da_acao(acao);
                                                    }
                                                } else if ui
                                                    .small_button(if acao.batizada {
                                                        "renomear"
                                                    } else {
                                                        "batizar"
                                                    })
                                                    .on_hover_text(if acao.batizada {
                                                        "troca o nome no arquivo e reponta os vínculos"
                                                    } else {
                                                        "dá um nome seu à função: renomear o botão não solta mais o corpo"
                                                    })
                                                    .clicked()
                                                {
                                                    self.abre_renomeador(&acao.funcao);
                                                }
                                            }
                                            if existe && ui.small_button("no código").clicked() {
                                                let nome = acao.funcao.clone();
                                                self.abre_funcao(&nome);
                                            }
                                            if acao.tela != tela_atual
                                                && ui.small_button("ir à tela").clicked()
                                            {
                                                self.switch_screen(&acao.tela);
                                            }
                                            if ui.small_button("no desenho").clicked() {
                                                let acao = acao.clone();
                                                self.acoes_ir_desenho(&acao);
                                            }
                                        },
                                    );
                                });
                                if form_aberto {
                                    ui.horizontal(|ui| {
                                        ui.add_space(16.0);
                                        ui.label(
                                            RichText::new("nome da função")
                                                .size(11.0)
                                                .color(MUTED),
                                        );
                                        ui.add_sized(
                                            [220.0, 24.0],
                                            egui::TextEdit::singleline(&mut self.acoes_nome)
                                                .font(egui::TextStyle::Monospace)
                                                .hint_text("ex.: salvar_pedido"),
                                        );
                                        let rotulo = if acao.codigo_solto.is_some() {
                                            "Criar com o código"
                                        } else {
                                            "Criar e amarrar"
                                        };
                                        if ui.button(rotulo).clicked()
                                            && let Some(form) = criando.clone()
                                        {
                                            self.acoes_criar(&form);
                                        }
                                        if ui.small_button("cancelar").clicked() {
                                            self.acoes_criando = None;
                                        }
                                    });
                                    if let Some(codigo) = &acao.codigo_solto {
                                        ui.horizontal(|ui| {
                                            ui.add_space(16.0);
                                            ui.label(
                                                RichText::new(panel::compacta(codigo, 78))
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(MUTED),
                                            )
                                            .on_hover_text(format!(
                                                "isto estava solto no vínculo e não rodava:\n{codigo}"
                                            ));
                                        });
                                    }
                                }
                            }
                            ui.add_space(4.0);
                        }
                        funcoes_do_arquivo_ui(ui, self, &idx, &renomeando, &busca, &achados);
                    });
                panel::footer(ui, |ui| {
                    if ui
                        .button("Reler o índice")
                        .on_hover_text("Cruza de novo o desenho com o handlers.rs.")
                        .clicked()
                    {
                        self.acoes_refresh = 0;
                    }
                    if ui
                        .button("Abrir handlers.rs")
                        .on_hover_text("O editor de código na primeira função do arquivo.")
                        .clicked()
                    {
                        let nome = idx
                            .funcoes
                            .first()
                            .map(|f| f.nome.clone())
                            .unwrap_or_default();
                        if nome.is_empty() {
                            self.toggle_code();
                        } else {
                            self.abre_funcao(&nome);
                        }
                    }
                });
            });
        self.acoes_window = aberto;
    }

    /// Acrescenta o stub que a geração escreveria e amarra a ação nele — o botão que
    /// existia só no desenho ganha corpo sem sair da janela.
    pub(crate) fn gera_stub_da_acao(&mut self, acao: &aether_codegen::Acao) {
        let origem = acao.origem();
        let fonte = self.handlers_texto();
        if aether_codegen::funcoes_do_arquivo(&fonte)
            .iter()
            .any(|f| f.nome == acao.funcao)
        {
            self.abre_funcao(&acao.funcao);
            return;
        }
        let corpo = aether_codegen::funcao_nova(&acao.funcao, std::slice::from_ref(&origem));
        self.handlers_buffer = Some(format!("{}{corpo}", fonte.trim_end_matches('\n')));
        self.handlers_dirty = true;
        let amarrada = self.aponte_acao(&acao.tela, acao.id, &acao.evento, &acao.funcao);
        self.rebuild_acoes();
        self.abre_funcao(&acao.funcao);
        self.message = if amarrada {
            format!("stub {} criado para {origem}.", acao.funcao)
        } else {
            format!(
                "stub {} criado. Abra a tela {} para amarrar o vínculo nele.",
                acao.funcao, acao.tela
            )
        };
    }
}

/// As telas com ação, na ordem em que o índice as percorre.
fn telas_do_indice(idx: &aether_codegen::Indice) -> Vec<String> {
    let mut out = Vec::new();
    for acao in &idx.acoes {
        if !out.contains(&acao.tela) {
            out.push(acao.tela.clone());
        }
    }
    out
}

/// A função com o corpo que estava solto no vínculo: as linhas recuadas dentro do
/// corpo, o mesmo cabeçalho `/// chamado por` dos stubs gerados.
fn corpo_de_codigo(nome: &str, codigo: &str, origem: &str) -> String {
    let mut out = String::from("\n");
    out.push_str(&format!("/// chamado por: {origem}\n"));
    out.push_str(&format!("pub fn {nome}(app: &mut App) {{\n"));
    for linha in codigo.lines() {
        let linha = linha.trim_end();
        if !linha.is_empty() {
            out.push_str("    ");
            out.push_str(linha);
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

/// Os vínculos `CallFunction(de)` de um documento, já reescritos com o nome novo.
fn renomeia_vinculos(doc: &DesignDocument, de: &str, para: &str) -> Vec<ComponentNode> {
    fn walk(node: &ComponentNode, de: &str, para: &str, fora: &mut Vec<ComponentNode>) {
        let chama = node
            .events
            .iter()
            .any(|b| matches!(&b.handler, EventHandler::CallFunction(n) if n == de));
        if chama {
            let mut trocado = node.clone();
            for binding in &mut trocado.events {
                if matches!(&binding.handler, EventHandler::CallFunction(n) if n == de) {
                    binding.handler = EventHandler::CallFunction(para.to_string());
                }
            }
            fora.push(trocado);
        }
        for child in &node.children {
            walk(child, de, para, fora);
        }
    }
    let mut fora = Vec::new();
    walk(&doc.root, de, para, &mut fora);
    fora
}

/// Põe o vínculo no caminho da função: cria quando o evento não tinha, troca quando
/// era código solto ou escrita de propriedade. `false` quando já era exatamente este
/// nome — o autor não precisa de um passo de undo para nada.
fn amarrar(node: &mut ComponentNode, id: ComponentId, evento: &str, nome: &str) -> bool {
    if let Some(binding) = node.events.iter_mut().find(|b| b.event_name == evento) {
        if matches!(&binding.handler, EventHandler::CallFunction(n) if n == nome) {
            return false;
        }
        binding.handler = EventHandler::CallFunction(nome.to_string());
        return true;
    }
    node.events.push(EventBinding {
        source: id,
        event_name: evento.to_string(),
        handler: EventHandler::CallFunction(nome.to_string()),
        nav: None,
        cursor: None,
    });
    true
}

/// A segunda metade da janela: o que existe no `handlers.rs`, quem chama cada um e o que o
/// corpo faz. É onde a pergunta "esta função ainda é de alguém?" e a "o que ela faz?" têm resposta.
fn funcoes_do_arquivo_ui(
    ui: &mut egui::Ui,
    ide: &mut AetherIde,
    idx: &aether_codegen::Indice,
    renomeando: &Option<String>,
    busca: &str,
    achados: &[aether_codegen::Achado],
) {
    panel::section(
        ui,
        "Funções do handlers.rs",
        Some(&panel::plural(idx.funcoes.len(), "função", "funções")),
    );
    if idx.funcoes.is_empty() {
        panel::empty_state(ui, "nenhuma função no arquivo — gere o projeto (Ctrl+G)");
        return;
    }
    if !idx.ajudas.is_empty() {
        ui.horizontal(|ui| {
            panel::chip(
                ui,
                &panel::plural(idx.ajudas.len(), "ajuda", "ajudas"),
                Tone::Neutral,
            )
            .on_hover_text(
                "fn privado ou método de impl: o buscador acha e o índice lê o corpo, mas \
                 nenhum evento do desenho pode apontar para aqui",
            );
        });
    }
    for funcao in &idx.funcoes {
        let quem = idx.quem_chama(&funcao.nome);
        let aberta = renomeando.as_deref() == Some(funcao.nome.as_str());
        if !bate_nome(&funcao.nome, &quem, busca, achados) {
            continue;
        }
        let eco = eco_do_corpo(&funcao.nome, busca, achados);
        let chamada = if !funcao.alcanca() {
            "fora do alcance do desenho".to_string()
        } else if quem.is_empty() {
            "ninguém chama".to_string()
        } else if quem.len() == 1 {
            quem[0].clone()
        } else {
            format!("{} chamam: {}", quem.len(), quem[0])
        };
        let fichas = funcao.prosa.rotulos();
        panel::line_row(ui, aberta, |ui| {
            let tom = if !funcao.alcanca() {
                Tone::Neutral
            } else if quem.is_empty() {
                Tone::Warn
            } else if funcao.stub {
                Tone::Neutral
            } else {
                Tone::Accent
            };
            ui.label(
                RichText::new(format!("{}:{}", funcao.linha, funcao.nome))
                    .monospace()
                    .size(11.5)
                    .color(tom.cor()),
            )
            .on_hover_text(if fichas.is_empty() {
                "a linha do arquivo onde a função começa — o corpo não faz nada que o índice conheça"
                    .to_string()
            } else {
                format!(
                    "a linha do arquivo onde a função começa\no corpo: {}",
                    fichas.join(" · ")
                )
            });
            ui.label(
                RichText::new(panel::compacta(&chamada, 42))
                    .size(11.0)
                    .color(MUTED),
            )
            .on_hover_text(if quem.is_empty() {
                "a função existe e nenhum evento do desenho a chama".to_string()
            } else {
                quem.join("\n")
            });
            if let Some(eco) = &eco {
                let trechos: Vec<String> = achados
                    .iter()
                    .filter(|a| a.funcao == funcao.nome)
                    .map(|a| format!("  {}: {}", a.linha, a.trecho))
                    .collect();
                let resposta = ui.add(
                    egui::Button::new(
                        RichText::new(eco)
                            .monospace()
                            .size(10.5)
                            .color(Tone::Accent.cor()),
                    )
                    .frame(false),
                );
                let hover = format!(
                    "a busca bateu no corpo:\n{}\nclica para descer à linha achada",
                    trechos.join("\n")
                );
                if resposta.on_hover_text(hover).clicked() {
                    let primeira = achados
                        .iter()
                        .find(|a| a.funcao == funcao.nome)
                        .map_or(funcao.linha, |a| a.linha);
                    ide.abre_linha(primeira);
                }
                for ficha in fichas.iter().take(2) {
                    panel::chip(ui, ficha, Tone::Neutral);
                }
            }
            if let Some(papel) = funcao.papel() {
                let irma = idx.quem_chama_no_arquivo(&funcao.nome);
                panel::chip(ui, papel, Tone::Neutral).on_hover_text(if irma.is_empty() {
                    "nenhum evento do desenho aponta para aqui e nenhum corpo chama este nome \
                     — o índice busca, mas quem escreve é você"
                        .to_string()
                } else {
                    format!("chamada por: {}", irma.join(", "))
                });
            }
            if funcao.stub && funcao.alcanca() {
                panel::chip(ui, "stub", Tone::Neutral)
                    .on_hover_text("corpo ainda é o placeholder do IDE");
            }
            if funcao.alcanca() && quem.is_empty() {
                panel::chip(ui, "órfã", Tone::Warn)
                    .on_hover_text("nenhuma ação do projeto chama esta função");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("renomear").clicked() {
                    ide.abre_renomeador(&funcao.nome);
                }
                if ui.small_button("no código").clicked() {
                    let nome = funcao.nome.clone();
                    ide.abre_funcao(&nome);
                }
            });
        });
        if aberta {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new("nome novo").size(11.0).color(MUTED));
                ui.add_sized(
                    [220.0, 24.0],
                    egui::TextEdit::singleline(&mut ide.acoes_nome)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("ex.: salvar_pedido"),
                );
                if ui.button("Renomear e repontar").clicked() {
                    let de = funcao.nome.clone();
                    ide.acoes_renomear(&de);
                }
                if ui.small_button("cancelar").clicked() {
                    ide.acoes_renomeando = None;
                }
            });
        }
    }
}

/// A busca também atravessa a lista de funções: nome, linha, quem chama e o corpo no arquivo.
fn bate_nome(nome: &str, quem: &[String], busca: &str, achados: &[aether_codegen::Achado]) -> bool {
    if busca.trim().is_empty() {
        return true;
    }
    let alvo = busca.trim().to_lowercase();
    format!("{nome} {}", quem.join(" "))
        .to_lowercase()
        .contains(&alvo)
        || achados.iter().any(|a| a.funcao == nome)
}

/// Onde a busca foi dita no corpo: a primeira linha e o trecho tal qual. `None` quando a
/// linha passou pelo nome — aí a janela não tem nada do arquivo para mostrar.
fn eco_do_corpo(nome: &str, busca: &str, achados: &[aether_codegen::Achado]) -> Option<String> {
    if busca.trim().is_empty() {
        return None;
    }
    achados
        .iter()
        .find(|a| a.funcao == nome)
        .map(|a| format!(":{}  {}", a.linha, panel::compacta(&a.trecho, 48)))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Botão "Salvar" com o vínculo dito, num app de uma tela. O buffer é um
    /// `handlers.rs` que não tem a função de propósito: sem isto o índice leria o
    /// esqueleto da geração e toda linha pareceria honesta.
    fn app_com_botao(
        handler: impl Fn(ComponentId) -> EventHandler,
        nav: Option<aether_core::NavTarget>,
    ) -> (AetherIde, ComponentId) {
        let mut button = ComponentNode::new(ComponentType::Button).with_name("Salvar");
        let id = button.id;
        button.events.push(EventBinding {
            source: id,
            event_name: "onClick".to_string(),
            handler: handler(id),
            nav,
            cursor: None,
        });
        let mut doc = DesignDocument::new("TelaPrincipal");
        doc.root.children.push(button);
        let app = AetherIde {
            doc,
            handlers_buffer: Some("// nada escrito ainda\n".to_string()),
            ..Default::default()
        };
        (app, id)
    }

    fn indo_para_cardapio(modo: aether_core::NavMode) -> aether_core::NavTarget {
        aether_core::NavTarget::to("Cardapio", modo)
    }

    fn escrevendo_salvar_on_click() -> String {
        "pub fn salvar_on_click(app: &mut App) {\n    app.pede_confirmacao();\n}\n".to_string()
    }

    #[test]
    fn o_indice_promete_o_nome_que_o_ui_rs_escreve() {
        let (mut app, id) =
            app_com_botao(|_| EventHandler::CallFunction("salvar_pedido".into()), None);
        app.rebuild_acoes();
        let acao = &app.acoes_indice.acoes[0];
        let ui = aether_codegen::ui_source(&app.doc);
        assert_eq!(acao.funcao, "salvar_pedido");
        assert!(
            ui.contains(&format!("crate::handlers::{}", acao.funcao)),
            "o índice aponta {} mas o ui.rs chama outra coisa:\n{ui}",
            acao.funcao
        );
        assert_eq!(
            aether_codegen::handler_for_event(&app.doc, id, "onClick").as_deref(),
            Some(acao.funcao.as_str())
        );
        // Com destino o `ui.rs` escreve uma closure; o nome prometido é o mesmo.
        let (mut indo, _) = app_com_botao(
            |_| EventHandler::CallFunction("salvar_pedido".into()),
            Some(indo_para_cardapio(aether_core::NavMode::Push)),
        );
        indo.rebuild_acoes();
        let ui = aether_codegen::ui_source(&indo.doc);
        assert!(
            ui.contains("crate::handlers::salvar_pedido(app);"),
            "com destino o corpo da closure tem que chamar a função do índice:\n{ui}"
        );
    }

    #[test]
    fn criar_a_funcao_batizada_fecha_a_linha_torta() {
        let (mut app, id) =
            app_com_botao(|_| EventHandler::CallFunction("salvar_pedido".into()), None);
        app.rebuild_acoes();
        assert_eq!(
            app.acoes_indice.sem_funcao,
            vec!["salvar_pedido".to_string()]
        );
        assert!(
            app.acoes_indice
                .defeito(&app.acoes_indice.acoes[0])
                .is_some_and(|d| d.contains("não existe"))
        );
        app.acoes_nome = "Salvar Pedido".into();
        app.acoes_criar(&CriandoAcao {
            tela: "TelaPrincipal".into(),
            id,
            componente: "Salvar".into(),
            evento: "onClick".into(),
            codigo: None,
        });
        let buffer = app.handlers_buffer.clone().unwrap();
        assert!(buffer.contains("/// chamado por: TelaPrincipal · Salvar [onClick]"));
        assert!(buffer.contains("pub fn salvar_pedido(app: &mut App) {"));
        assert!(app.handlers_dirty, "o buffer fica sujo para o autor salvar");
        assert_eq!(app.jump_fn.as_deref(), Some("salvar_pedido"));
        assert!(app.code_window, "criar a função leva o editor até ela");
        app.rebuild_acoes();
        assert!(app.acoes_indice.sem_funcao.is_empty());
        assert!(
            app.acoes_indice
                .defeito(&app.acoes_indice.acoes[0])
                .is_none()
        );
    }

    #[test]
    fn codigo_solto_vira_funcao_carregando_o_corpo() {
        let (mut app, id) = app_com_botao(
            |_| EventHandler::RustCode("app.message(\"oi\");".into()),
            None,
        );
        app.rebuild_acoes();
        let acao = app.acoes_indice.acoes[0].clone();
        assert_eq!(acao.funcao, "salvar_on_click");
        assert!(
            app.acoes_indice
                .defeito(&acao)
                .is_some_and(|d| d.contains("nada roda"))
        );
        app.abre_criador(&acao);
        let form = app.acoes_criando.clone().unwrap();
        app.acoes_criar(&form);
        let buffer = app.handlers_buffer.clone().unwrap();
        assert!(
            buffer.contains("pub fn salvar_on_click(app: &mut App) {\n    app.message(\"oi\");\n}"),
            "o corpo tinha que entrar recuado na função: {buffer}"
        );
        let node = app.doc.root.find(id).unwrap();
        assert!(
            matches!(&node.events[0].handler, EventHandler::CallFunction(n) if n == "salvar_on_click")
        );
        app.rebuild_acoes();
        assert!(app.acoes_indice.nao_rodam.is_empty());
        assert_eq!(app.acoes_indice.orfas, Vec::<String>::new());
    }

    #[test]
    fn batizar_carrega_o_corpo_e_escreve_o_vinculo() {
        let (mut app, id) = app_com_botao(
            |alvo| {
                EventHandler::SetProperty(
                    alvo,
                    "text".into(),
                    aether_core::PropertyValue::String("x".into()),
                )
            },
            Some(indo_para_cardapio(aether_core::NavMode::Replace)),
        );
        app.handlers_buffer = Some(escrevendo_salvar_on_click());
        app.rebuild_acoes();
        let acao = app.acoes_indice.acoes[0].clone();
        assert!(!acao.batizada);
        assert_eq!(acao.funcao, "salvar_on_click");
        assert!(app.acoes_indice.defeito(&acao).is_some());
        app.abre_renomeador(&acao.funcao);
        app.acoes_nome = "confirmar pedido".into();
        app.acoes_renomear("salvar_on_click");
        let buffer = app.handlers_buffer.clone().unwrap();
        assert!(buffer.contains("pub fn confirmar_pedido(app: &mut App) {"));
        assert!(!buffer.contains("fn salvar_on_click("));
        assert!(
            buffer.contains("app.pede_confirmacao();"),
            "o corpo escrito do autor sobrevive à renomeação"
        );
        let node = app.doc.root.find(id).unwrap();
        assert!(
            matches!(&node.events[0].handler, EventHandler::CallFunction(n) if n == "confirmar_pedido"),
            "renomear um nome derivado sem amarrar o vínculo deixa o ui.rs chamando nada"
        );
        assert!(node.events[0].nav.is_some(), "o destino não se perde");
        app.rebuild_acoes();
        assert!(
            app.acoes_indice
                .defeito(&app.acoes_indice.acoes[0])
                .is_none()
        );
    }

    #[test]
    fn congelar_fixa_o_nome_antes_de_renomear_o_botao() {
        let (mut app, id) = app_com_botao(
            |alvo| {
                EventHandler::SetProperty(
                    alvo,
                    "text".into(),
                    aether_core::PropertyValue::String("x".into()),
                )
            },
            Some(indo_para_cardapio(aether_core::NavMode::Replace)),
        );
        app.handlers_buffer = Some(escrevendo_salvar_on_click());
        app.rebuild_acoes();
        assert_eq!(app.congelar_acoes(), 1);
        let node = app.doc.root.find(id).unwrap();
        assert!(
            matches!(&node.events[0].handler, EventHandler::CallFunction(n) if n == "salvar_on_click")
        );
        assert!(app.history.can_undo(), "a fixação é desfazível");
        // A renomeação que antes órfava o corpo agora só troca a etiqueta do desenho.
        let mut trocado = node.clone();
        trocado.name = Some("Guardar".into());
        app.history
            .execute(Box::new(UpdateComponentCommand::new(trocado)), &mut app.doc);
        app.rebuild_acoes();
        let acao = &app.acoes_indice.acoes[0];
        assert_eq!(acao.funcao, "salvar_on_click");
        assert!(acao.batizada);
        assert!(app.acoes_indice.defeito(acao).is_none());
    }

    #[test]
    fn tela_guardada_amarra_no_historico_dela_e_a_de_disco_nao() {
        let (mut app, _) = app_com_botao(|_| EventHandler::CallFunction("um".into()), None);
        app.project = AppProject::new("app");
        app.project_path = "app/app.aetherproj".into();
        app.project.screens.push(aether_core::ScreenRef {
            name: "Segunda".into(),
            file: "segunda.aether".into(),
        });
        let mut doc2 = DesignDocument::new("Segunda");
        let mut sair = ComponentNode::new(ComponentType::Button).with_name("Sair");
        let id2 = sair.id;
        sair.events.push(EventBinding {
            source: id2,
            event_name: "onClick".to_string(),
            handler: EventHandler::CallFunction("sair".into()),
            nav: None,
            cursor: None,
        });
        doc2.root.children.push(sair);
        app.stored.insert(
            "Segunda".into(),
            ScreenState {
                doc: doc2.clone(),
                saved: doc2.to_ron().unwrap(),
                history: CommandHistory::new(),
                file_path: "segunda.aether".into(),
                handlers: None,
                handlers_dirty: false,
            },
        );
        assert!(app.aponte_acao("Segunda", id2, "onClick", "sair_do_app"));
        assert!(
            app.stored["Segunda"].history.can_undo(),
            "o undo viaja com a tela, não com a que está na frente"
        );
        let achado = app.stored["Segunda"].doc.root.find(id2).unwrap();
        assert!(
            matches!(&achado.events[0].handler, EventHandler::CallFunction(n) if n == "sair_do_app")
        );
        app.project.screens.push(aether_core::ScreenRef {
            name: "Terceira".into(),
            file: "terceira.aether".into(),
        });
        assert!(
            !app.aponte_acao("Terceira", id2, "onClick", "x"),
            "tela que só existe no arquivo não é escrita por trás"
        );
    }

    #[test]
    fn uma_busca_so_acessa_tudo_da_linha() {
        let (mut app, _) = app_com_botao(
            |_| EventHandler::CallFunction("nao_existe".into()),
            Some(indo_para_cardapio(aether_core::NavMode::Push)),
        );
        app.rebuild_acoes();
        let acao = &app.acoes_indice.acoes[0];
        let defeito = app.acoes_indice.defeito(acao);
        assert!(bate(acao, defeito, "salvar", &[]));
        assert!(bate(acao, defeito, "cardapio", &[]));
        assert!(bate(acao, defeito, "onClick", &[]));
        assert!(bate(acao, defeito, "não existe", &[]));
        assert!(!bate(acao, defeito, "cardapio2", &[]));
        assert!(passa(acao, FiltroAcao::Batizadas, &app.acoes_indice));
        assert!(!passa(acao, FiltroAcao::Derivadas, &app.acoes_indice));
        assert!(passa(acao, FiltroAcao::Tortas, &app.acoes_indice));
        assert!(bate_nome(
            "salvar_pedido",
            &["Pedido · Salvar [onClick]".into()],
            "pedido",
            &[]
        ));
        assert!(!bate_nome("salvar_pedido", &[], "outro", &[]));
        assert_eq!(
            corpo_de_codigo(
                "salvar_pedido",
                "app.message(\"a\");\napp.message(\"b\");",
                "X · Salvar [onClick]"
            ),
            "\n/// chamado por: X · Salvar [onClick]\npub fn salvar_pedido(app: &mut App) {\n    app.message(\"a\");\n    app.message(\"b\");\n}\n"
        );
    }

    #[test]
    fn a_busca_puxa_a_linha_pelo_que_o_corpo_faz() {
        let (mut app, _) = app_com_botao(
            |_| EventHandler::CallFunction("salvar_on_click".into()),
            None,
        );
        app.handlers_buffer = Some(
            "pub fn salvar_on_click(app: &mut App) {\n    let Some(f) = app.fonte(\"pedido\") else { return };\n    app.set_text(\"cliente\", f.texto(\"nome\"));\n}\n"
                .to_string(),
        );
        app.acoes_busca = "cliente".into();
        app.rebuild_acoes();
        let acao = &app.acoes_indice.acoes[0];
        assert!(
            bate(
                acao,
                app.acoes_indice.defeito(acao),
                "cliente",
                &app.acoes_corpo
            ),
            "a ação passa pela busca mesmo sem a palavra no desenho: {:?}",
            app.acoes_corpo
        );
        assert!(bate_nome(
            "salvar_on_click",
            &[],
            "cliente",
            &app.acoes_corpo
        ));
        assert!(!bate_nome("outra_funcao", &[], "cliente", &app.acoes_corpo));
        let eco = eco_do_corpo("salvar_on_click", "cliente", &app.acoes_corpo)
            .expect("a janela diz onde no corpo a palavra foi dita");
        assert!(eco.contains(":3"), "{eco}");
        assert!(eco.contains("app.set_text"), "{eco}");
        let prosa = app.acoes_indice.prosa_de("salvar_on_click").unwrap();
        assert_eq!(prosa.fontes, vec!["pedido".to_string()]);
        assert_eq!(prosa.escreve, vec!["cliente".to_string()]);
        assert_eq!(prosa.le, vec!["nome".to_string()]);
        app.acoes_busca = String::new();
        app.rebuild_acoes();
        assert!(app.acoes_corpo.is_empty(), "busca vazia não varre corpo");
        assert!(eco_do_corpo("salvar_on_click", "", &app.acoes_corpo).is_none());
    }

    /// A ajuda escrita à mão entra no índice pelo que é: buscável, lida, e nunca órfã — órfã é
    /// a acusação de que o desenho prometeu algo que ninguém chama, e o desenho não chama ajuda.
    #[test]
    fn a_ajuda_do_arquivo_e_buscaria_mas_nao_orfa() {
        let (mut app, _) = app_com_botao(
            |_| EventHandler::CallFunction("salvar_on_click".into()),
            None,
        );
        app.handlers_buffer = Some(
            "pub fn salvar_on_click(app: &mut App) {\n    prepara(app);\n}\n\nfn prepara(app: &mut App) {\n    app.set_text(\"cliente\", \"x\");\n}\n"
                .to_string(),
        );
        app.acoes_busca = "cliente".into();
        app.rebuild_acoes();
        assert_eq!(
            app.acoes_corpo
                .iter()
                .map(|a| (a.funcao.as_str(), a.linha))
                .collect::<Vec<_>>(),
            vec![("prepara", 6)],
            "a busca desce no corpo da ajuda: {:?}",
            app.acoes_corpo
        );
        assert_eq!(app.acoes_indice.ajudas, vec!["prepara".to_string()]);
        assert!(
            app.acoes_indice.orfas.is_empty(),
            "{:?}",
            app.acoes_indice.orfas
        );
        assert_eq!(
            app.acoes_indice.quem_chama_no_arquivo("prepara"),
            vec!["salvar_on_click".to_string()]
        );
    }

    /// O eco não é enfeite: bater nele pede ao editor a linha onde a palavra foi escrita, que é
    /// outra linha que a declaração da função.
    #[test]
    fn bater_no_eco_abre_o_codigo_na_linha_achada() {
        let (mut app, _) = app_com_botao(
            |_| EventHandler::CallFunction("salvar_on_click".into()),
            None,
        );
        app.handlers_buffer = Some(
            "pub fn salvar_on_click(app: &mut App) {\n    prepara(app);\n}\n\nfn prepara(app: &mut App) {\n    app.set_text(\"cliente\", \"x\");\n}\n"
                .to_string(),
        );
        app.acoes_busca = "cliente".into();
        app.acoes_window = true;
        app.acoes_refresh = 0;
        app.rebuild_acoes();
        let ctx = egui::Context::default();
        let mut alvo: Option<egui::Rect> = None;
        for n in 0..3 {
            let saida = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 1200.0),
                    )),
                    time: Some(n as f64 * 0.1),
                    ..Default::default()
                },
                |ctx| app.show_acoes_window(ctx),
            );
            alvo = None;
            for clipped in &saida.shapes {
                colecta_texto(&clipped.shape, &mut |texto, rect| {
                    if texto.starts_with(":6") {
                        alvo = Some(*rect);
                    }
                });
            }
        }
        let ponto = alvo.expect("a linha achada foi pintada").center();
        for pressionado in [false, false, true, false] {
            let instante = ctx.input(|i| i.time) + 0.01;
            let mut entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                time: Some(instante),
                ..Default::default()
            };
            entrada.events.push(egui::Event::PointerMoved(ponto));
            entrada.events.push(egui::Event::PointerButton {
                pos: ponto,
                button: egui::PointerButton::Primary,
                pressed: pressionado,
                modifiers: egui::Modifiers::NONE,
            });
            let _ = ctx.run(entrada, |ctx| app.show_acoes_window(ctx));
        }
        assert_eq!(app.jump_linha, Some(6), "o clique não pediu a linha achada");
        assert_eq!(app.code_tab, CodeTab::Handlers);
        assert!(app.code_window, "o editor de código tem que abrir junto");
    }

    /// O inspetor não conhece o `ui.rs`: é daqui que ele aprende o nome, e o nome tem que
    /// ser o mesmo que o índice e a geração escrevem.
    #[test]
    fn o_inspetor_recebe_o_mesmo_nome_do_indice() {
        let (mut app, id) = app_com_botao(
            |_| EventHandler::RustCode("app.message(\"oi\");".into()),
            Some(indo_para_cardapio(aether_core::NavMode::Replace)),
        );
        app.rebuild_acoes();
        let nomes = nomes_para_inspetor(&app.doc, &Default::default());
        let clic = nomes
            .iter()
            .find(|nome| nome.id == id && nome.evento == "onClick")
            .expect("o onClick do botão tem que chegar ao inspetor");
        let acao = &app.acoes_indice.acoes[0];
        assert_eq!(clic.funcao, acao.funcao);
        assert_eq!(clic.batizada, acao.batizada);
        assert!(
            !clic.mudo,
            "o vínculo que viaja para uma tela roda alguma coisa"
        );
        app.doc.root.children.iter_mut().for_each(|n| {
            if let Some(b) = n.events.iter_mut().find(|b| b.event_name == "onClick") {
                b.handler = EventHandler::CallFunction("salvar_pedido".into());
            }
        });
        let depois = nomes_para_inspetor(&app.doc, &Default::default());
        let clic = depois
            .iter()
            .find(|nome| nome.id == id && nome.evento == "onClick")
            .unwrap();
        assert_eq!(clic.funcao, "salvar_pedido");
        assert!(clic.batizada);
    }

    /// A renomeação pelo inspetor é o caminho que órfava o corpo escrito: a etiqueta nova
    /// entra junto com a fixação do nome, num passo que o Ctrl+Z ainda desfaz.
    #[test]
    fn renomear_no_inspetor_fixa_o_nome_antes_de_trocar_a_etiqueta() {
        let (mut app, id) = app_com_botao(
            |alvo| {
                EventHandler::SetProperty(
                    alvo,
                    "text".into(),
                    aether_core::PropertyValue::String("x".into()),
                )
            },
            Some(indo_para_cardapio(aether_core::NavMode::Replace)),
        );
        app.handlers_buffer = Some(escrevendo_salvar_on_click());
        let mut trocado = app.doc.root.find(id).unwrap().clone();
        trocado.name = Some("Guardar".into());
        app.aplica_inspetor(trocado);
        let node = app.doc.root.find(id).unwrap();
        assert_eq!(node.name.as_deref(), Some("Guardar"));
        assert!(
            matches!(&node.events[0].handler, EventHandler::CallFunction(n) if n == "salvar_on_click"),
            "a etiqueta mudou e o corpo escrito ficou órfão: {:?}",
            node.events[0].handler
        );
        assert!(
            app.handlers_buffer
                .as_deref()
                .is_some_and(|b| b.contains("fn salvar_on_click(")),
            "o corpo do autor continua no arquivo"
        );
        app.rebuild_acoes();
        assert!(
            app.acoes_indice
                .defeito(&app.acoes_indice.acoes[0])
                .is_none()
        );
    }

    /// Sem corpo escrito atrás do nome derivado, trocar a etiqueta não fixa nada: não se
    /// cria vínculo para um stub vazio.
    #[test]
    fn renomear_um_botao_vazio_nao_inventa_vinculo() {
        let (mut app, id) = app_com_botao(
            |alvo| {
                EventHandler::SetProperty(
                    alvo,
                    "text".into(),
                    aether_core::PropertyValue::String("x".into()),
                )
            },
            Some(indo_para_cardapio(aether_core::NavMode::Replace)),
        );
        let mut trocado = app.doc.root.find(id).unwrap().clone();
        trocado.name = Some("Guardar".into());
        app.aplica_inspetor(trocado);
        let node = app.doc.root.find(id).unwrap();
        assert!(
            matches!(&node.events[0].handler, EventHandler::SetProperty(..)),
            "nada foi escrito, nada havia que fixar"
        );
    }

    /// A janela é o que o autor lê: a linha torto tem que mostrar o nome, o defeito e o
    /// botão que cria a função — sem isso ele continua sem saber como chegou ali.
    #[test]
    fn a_janela_pinta_a_linha_o_defeito_e_o_criador() {
        let (mut app, _) =
            app_com_botao(|_| EventHandler::CallFunction("salvar_pedido".into()), None);
        app.acoes_window = true;
        app.acoes_refresh = 0;
        let ctx = egui::Context::default();
        let mut pintados: Vec<String> = Vec::new();
        for _ in 0..3 {
            let entrada = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                ..Default::default()
            };
            let saida = ctx.run(entrada, |ctx| app.show_acoes_window(ctx));
            pintados.clear();
            for clipped in &saida.shapes {
                colecta_texto(&clipped.shape, &mut |texto, _| {
                    pintados.push(texto.to_string());
                });
            }
        }
        assert!(
            pintados.iter().any(|t| t == "→ salvar_pedido"),
            "a linha não mostra a função prometida: {pintados:?}"
        );
        assert!(
            pintados
                .iter()
                .any(|t| t.contains("TelaPrincipal") && t.contains("Salvar")),
            "a linha não diz de onde vem: {pintados:?}"
        );
        assert!(
            pintados.iter().any(|t| t.contains("ação torta")),
            "o contador de tortas sumiu do cabeçalho"
        );
        assert!(
            pintados
                .iter()
                .any(|t| t.contains("criar") || t.contains("virar função")),
            "sem o botão criador a janela não responde a pergunta do autor"
        );
    }

    fn colecta_texto(forma: &egui::Shape, visita: &mut impl FnMut(&str, &egui::Rect)) {
        match forma {
            egui::Shape::Text(t) => visita(
                t.galley.text(),
                &egui::Rect::from_min_size(t.pos, t.galley.size()),
            ),
            egui::Shape::Vec(lista) => {
                for s in lista {
                    colecta_texto(s, visita);
                }
            }
            _ => {}
        }
    }
}
