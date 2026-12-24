//! O painel Fontes de dados: a tabela, o conector e os registros.

use crate::*;

/// Teto da coluna de detalhe do painel Fontes. Constante de propósito: derivar o teto do
/// espaço disponível é a escada que cresce um tique por quadro — o `ScrollArea` só encolhe
/// o que já foi pedido, então pedir o disponível devolve o disponível pedido.
const TETO_DA_COLUNA: f32 = 420.0;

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
        self.fechar_edicoes_de_fonte();
    }

    /// Fecha o que o painel abre sob demanda: um gesto mudou o esquema, a linha ou a
    /// fonte, e nenhum editor pode ficar apontando para o que não existe mais.
    pub(crate) fn fechar_edicoes_de_fonte(&mut self) {
        self.data_edit = None;
        self.data_edit_row.clear();
        self.data_col_sel = None;
        self.data_adding_col = false;
        self.data_renaming = false;
        self.data_creating = false;
        // A prévia de escrita é de uma linha e de uma operação: mexeu no esquema ou na fonte,
        // ela descreve um pedido que não existe mais.
        self.confirm_escrita = None;
    }

    /// Bater numa fonte da lista troca o inspetor inteiro: o campo de origem, a coluna
    /// marcada e o registro em edição são da fonte anterior e não podem acompanhar.
    pub(crate) fn escolher_fonte(&mut self, nome: &str) {
        if self.data_selected.as_deref() == Some(nome) {
            return;
        }
        self.data_selected = Some(nome.to_string());
        self.data_rename = nome.to_string();
        self.data_origem = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.origem.clone())
            .unwrap_or_default();
        self.data_origem_de = nome.to_string();
        self.data_operacao = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.escrita.clone())
            .unwrap_or_default();
        self.data_operacao_de = nome.to_string();
        self.data_feed = None;
        self.fechar_edicoes_de_fonte();
    }

    pub(crate) fn desfazer_fontes(&mut self) {
        let Some(undo) = self.data_undo.take() else {
            return;
        };
        self.project.sources = undo.sources;
        // Desfazer devolve as linhas de antes, e o retrato volta junto: sem isto a
        // recarga automática leria o próprio desfazer como «edição do autor» e se calaria.
        self.semear_estampas();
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
        self.fechar_edicoes_de_fonte();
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
        // O retrato e a idade são do que a fonte já viveu, não do nome: renomear não
        // apaga o que se sabe sobre ela — nem a recarga que já se calou.
        if let Some(estampa) = self.fonte_estampa.remove(de) {
            self.fonte_estampa.insert(para.clone(), estampa);
        }
        if let Some(lida) = self.fonte_lida_em.remove(de) {
            self.fonte_lida_em.insert(para.clone(), lida);
        }
        if self.fonte_recusada.remove(de) {
            self.fonte_recusada.insert(para.clone());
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
        self.fonte_estampa.remove(nome);
        self.fonte_lida_em.remove(nome);
        self.fonte_recusada.remove(nome);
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
        let origem = fonte.origem.clone().unwrap_or_default();
        let estampa = estampa_da_fonte(&fonte);
        self.touch_fontes();
        if let Some(alvo) = self.project.fonte_mut(nome) {
            alvo.campos = fonte.campos;
            alvo.linhas = fonte.linhas;
            alvo.origem = fonte.origem;
        }
        // Importar é gesto deliberado do autor: o retrato passa a ser o CSV que ele
        // trouxe, e a recarga automática volta a ter com o que comparar.
        self.fonte_estampa.insert(nome.to_string(), estampa);
        self.fonte_recusada.remove(nome);
        // O campo de origem é o retrato da fonte: se ele ficou com o texto antigo,
        // "ligar" em seguida gravaria o conector que o CSV já tinha trocado.
        if self.data_origem_de == nome {
            self.data_origem = origem;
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

    /// Grava a operação de escrita da fonte: verbo + endereço, um texto só como a origem.
    /// No manifesto entra a forma canônica — verbo em caixa alta — porque `put` e `PUT`
    /// gravando diferente seria ruído no arquivo versionado.
    pub(crate) fn ligar_operacao(&mut self, nome: &str, texto: &str) {
        let bruto = texto.trim().to_string();
        let operacao = match aether_core::Operacao::analisar(&bruto) {
            Ok(operacao) => operacao,
            Err(erro) => {
                self.data_feed = Some((false, erro.to_string()));
                return;
            }
        };
        let Some(fonte) = self.project.fonte(nome) else {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        };
        // A origem é a dona do acesso: foi ela que o autor abasteceu de `%VAR%`, então uma
        // operação que sai dela levaria o cabeçalho para um servidor não escolhido.
        if let Some(erro) = conferir_operacao(fonte, operacao.as_ref()) {
            self.data_feed = Some((false, erro));
            return;
        }
        let gravar = operacao.map(|op| op.escrever()).unwrap_or_default();
        self.touch_fontes();
        if let Some(alvo) = self.project.fonte_mut(nome) {
            alvo.escrita = (!gravar.is_empty()).then(|| gravar.clone());
        }
        self.data_operacao = gravar.clone();
        self.data_feed = Some((
            true,
            if gravar.is_empty() {
                format!(
                    "{nome}: volta a ser só de leitura — \"gravar na origem\" reescreve o arquivo"
                )
            } else {
                format!("{nome}: escreve linha por linha em {gravar} — o botão da linha manda")
            },
        ));
    }

    /// A operação declarada sobre uma origem REST viva: é o que acende o botão da linha. \
    /// Nota de exibição no lugar do conector não conta — sem endereço não há para onde mandar.
    pub(crate) fn escrita_pronta(&self, nome: &str) -> Option<(aether_core::Operacao, String)> {
        let fonte = self.project.fonte(nome)?;
        let operacao = fonte.operacao().ok().flatten()?;
        let origem = fonte.origem.clone()?;
        matches!(
            aether_core::Conector::analisar(&origem).ok().flatten(),
            Some(aether_core::Conector::Http { .. })
        )
        .then(|| (operacao, origem))
    }

    /// O que a linha mandaria, montado sem tocar na rede. A prévia é o ensaio do aperto: ver o
    /// `{id}` preenchido e o corpo sem as células vazias antes de apertar "Mandar".
    pub(crate) fn preparar_escrita(&mut self, nome: &str, linha: usize) {
        let Some((operacao, origem)) = self.escrita_pronta(nome) else {
            self.data_feed = Some((
                false,
                format!("{nome}: ligue a origem REST e declare a operação antes de mandar"),
            ));
            return;
        };
        let Some(registro) = self
            .project
            .fonte(nome)
            .filter(|fonte| linha < fonte.linhas.len())
            .map(|fonte| fonte.registro(linha))
        else {
            self.data_feed = Some((
                false,
                format!("{nome}: a linha {} não existe mais", linha + 1),
            ));
            return;
        };
        match aether_data::prever(&operacao, &origem, &registro) {
            Err(erro) => self.data_feed = Some((false, erro)),
            Ok(previa) => {
                self.confirm_escrita = Some(Escrita {
                    fonte: nome.to_string(),
                    linha,
                    origem,
                    operacao: operacao.escrever(),
                    previa,
                });
            }
        }
    }

    /// O aperto no "Mandar" da confirmação. A linha é relida na hora: entre ver a prévia e
    /// apertar, o autor pode ter corrigido uma célula, e o que sai é o que estiver declarado.
    pub(crate) fn mandar_escrita(&mut self) {
        let Some(Escrita {
            fonte,
            linha,
            origem,
            operacao,
            ..
        }) = self.confirm_escrita.take()
        else {
            return;
        };
        let declarada = match aether_core::Operacao::analisar(&operacao) {
            Ok(declarada) => declarada,
            Err(erro) => {
                self.data_feed = Some((false, erro.to_string()));
                return;
            }
        };
        let Some(operacao) = declarada else {
            self.message = format!("{fonte}: a operação saiu do manifesto — nada foi mandado");
            return;
        };
        let Some(registro) = self
            .project
            .fonte(&fonte)
            .filter(|f| linha < f.linhas.len())
            .map(|f| f.registro(linha))
        else {
            self.data_feed = Some((
                false,
                format!("{fonte}: a linha {} não existe mais", linha + 1),
            ));
            return;
        };
        match aether_data::enviar(&operacao, &origem, &registro) {
            Err(erro) => self.data_feed = Some((false, erro)),
            Ok(envio) => {
                let resumo = envio.resumo();
                self.data_feed = Some((true, resumo.clone()));
                self.message = format!("{fonte}: {resumo}");
            }
        }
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

    /// O botão do autor: a leitura sai da thread da janela e as linhas entram no
    /// desenho quando chegam. É o mesmo caminho da recarga do prazo, com `auto` falso
    /// para que o gesto entre no desfazer e marque o projeto como não salvo.
    pub(crate) fn buscar_linhas(&mut self, nome: &str) {
        self.disparar_busca(nome, false);
    }

    /// Abre o conector numa thread. Uma busca por vez: fila só serviria para engolir o
    /// que o autor já substituiu, e o prazo recarrega sozinho no tique seguinte.
    ///
    /// `auto` é o prazo vencendo. Essa recarga não é gesto do autor, então não entra no
    /// desfazer nem marca o projeto como não salvo — o manifesto é a reserva que o app
    /// gerado abre, e salvar é decisão de quem escreve.
    pub(crate) fn disparar_busca(&mut self, nome: &str, auto: bool) {
        if self.fonte_em_voo.is_some() {
            return;
        }
        let Some(origem) = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.origem.clone())
        else {
            self.data_feed = Some((false, "escreva a origem antes de buscar".into()));
            return;
        };
        let base = self.project_folder();
        let (tx, rx) = std::sync::mpsc::channel();
        let (em_arquivo, origem_em_arquivo) = (nome.to_string(), origem.clone());
        std::thread::spawn(move || {
            let resultado = aether_data::fonte(&em_arquivo, &origem_em_arquivo, &base);
            // Se o painel fechou a janela, o receptor morreu: o retorno não tem para onde
            // ir e `let _` é o silêncio certo, não um erro a reportar.
            let _ = tx.send(RetornoBusca {
                nome: em_arquivo,
                origem: origem_em_arquivo,
                auto,
                resultado,
            });
        });
        self.fonte_em_voo = Some((nome.to_string(), origem));
        self.fonte_rx = Some(rx);
        self.fonte_lida_em
            .insert(nome.to_string(), std::time::Instant::now());
        self.data_refresh = 0;
        if auto {
            self.message = format!("{nome}: recarregando do conector…");
        } else {
            // O gesto do autor é imediato no painel; o desfazer só nasce se a leitura
            // entregar algo — busca que não abre não deixa nada para desfazer.
            self.data_feed = Some((true, "lendo a origem…".into()));
        }
    }

    /// Colhe o que a thread devolveu. Chamado no topo de `update`, ao lado de
    /// `poll_run`: o IDE não tem outro trabalho adiado por quadro.
    pub(crate) fn poll_fontes(&mut self) {
        let Some(rx) = self.fonte_rx.take() else {
            return;
        };
        let mut retornos = Vec::new();
        while let Ok(retorno) = rx.try_recv() {
            retornos.push(retorno);
        }
        if retornos.is_empty() {
            // A thread ainda trabalha: o canal fica até o retorno chegar.
            self.fonte_rx = Some(rx);
            return;
        }
        for retorno in retornos {
            self.aplicar_busca(retorno);
        }
    }

    /// Deposita o que a busca devolveu na fonte, se ela ainda é a mesma fonte.
    fn aplicar_busca(&mut self, retorno: RetornoBusca) {
        let RetornoBusca {
            nome,
            origem,
            auto,
            resultado,
        } = retorno;
        self.fonte_em_voo = None;
        let dados = match resultado {
            Ok(dados) => dados,
            Err(erro) => {
                // Nenhum dado é apagado — o desenho fica como estava. A tentativa entra no
                // relógio para o prazo voltar a vencer só depois do prazo inteiro: uma
                // origem fora do ar não pode virar leitura a cada 250 ms.
                self.fonte_lida_em
                    .insert(nome.clone(), std::time::Instant::now());
                self.data_feed = Some((false, erro.clone()));
                self.message =
                    format!("{nome}: a origem não abriu — {erro}. O desenho ficou como estava");
                return;
            }
        };
        // A fonte pode ter sido renomeada, apagada ou religada enquanto a rede trabalhava.
        let Some(fonte) = self.project.fonte(&nome) else {
            self.fonte_estampa.remove(&nome);
            self.fonte_lida_em.remove(&nome);
            self.fonte_recusada.remove(&nome);
            return;
        };
        if fonte.origem.as_deref() != Some(origem.as_str()) {
            return;
        }
        let estampa = estampa_da_fonte(&dados);
        // Recarga automática não passa por cima do que o autor escreveu na grade: a
        // estampa é a prova de que as linhas ainda são as que o conector entregou.
        if auto
            && self
                .fonte_estampa
                .get(&nome)
                .is_some_and(|anterior| anterior != &estampa)
        {
            self.fonte_recusada.insert(nome.clone());
            self.message = format!(
                "{nome}: o conector mudou, mas sua grade tem edições — o aperto no botão é que passa por cima"
            );
            return;
        }
        let (colunas, linhas) = (dados.campos.len(), dados.linhas.len());
        // Uma linha em edição numa fonte que encolheu aponta para o vazio.
        if self
            .data_edit
            .as_ref()
            .is_some_and(|(em_edicao, indice)| em_edicao == &nome && *indice >= linhas)
        {
            self.data_edit = None;
            self.data_edit_row.clear();
        }
        // O gesto do autor entra no desfazer e marca o projeto como não salvo. A
        // recarga automática não: ela não é gesto, e o desfazer de um nível só seria
        // evitado pela própria recarga.
        if !auto {
            self.touch_fontes();
        }
        let alvo = self
            .project
            .fonte_mut(&nome)
            .expect("a fonte foi conferida acima");
        alvo.campos = dados.campos;
        alvo.linhas = dados.linhas;
        self.fonte_estampa.insert(nome.clone(), estampa);
        self.fonte_lida_em
            .insert(nome.clone(), std::time::Instant::now());
        // O aperto no botão é o autor dizendo «passa por cima»: o silêncio da recarga
        // automática acaba aqui.
        self.fonte_recusada.remove(&nome);
        self.data_refresh = 0;
        if auto {
            self.message =
                format!("{nome}: recarregado · {colunas} colunas e {linhas} linhas do conector");
        } else {
            self.data_feed = Some((
                true,
                format!("{colunas} colunas · {linhas} linhas de {origem}"),
            ));
            self.message =
                format!("{nome}: {colunas} colunas e {linhas} linhas do conector · Ctrl+S salva");
        }
    }

    /// Recarrega a fonte na frente do painel quando o prazo venceu. Só ela: recarregar o
    /// projeto inteiro a cada tique seria ler o disco sem ninguém pedindo.
    pub(crate) fn regar_vencidas(&mut self) {
        if !self.auto_busca || !self.data_window {
            return;
        }
        let Some(nome) = self.data_selected.clone() else {
            return;
        };
        if self.fonte_recusada.contains(&nome) {
            // A recarga se calou nesta fonte: só o aperto no botão a religa.
            return;
        }
        let Some(prazo) = self.project.fonte(&nome).and_then(DataSource::prazo) else {
            return;
        };
        let venceu = self
            .fonte_lida_em
            .get(&nome)
            .is_none_or(|lida| lida.elapsed().as_secs() >= u64::from(prazo));
        if venceu {
            self.disparar_busca(&nome, true);
        }
    }

    /// Quanto tempo a janela parada pode dormir sem mentir. O teto de 1 s é o piso da
    /// honestidade da idade pintada; o piso de 250 ms é o teto da CPU.
    pub(crate) fn proxima_recarga(&self) -> Option<std::time::Duration> {
        if self.fonte_em_voo.is_some() {
            // A thread não acorda a janela: um tique curto até o retorno chegar.
            return Some(std::time::Duration::from_millis(250));
        }
        if !self.data_window || !self.auto_busca {
            return None;
        }
        let nome = self.data_selected.as_deref()?;
        if self.fonte_recusada.contains(nome) {
            return None;
        }
        let fonte = self.project.fonte(nome)?;
        if !fonte.viva() {
            return None;
        }
        let prazo = u64::from(fonte.prazo()?);
        let idade = self.fonte_lida_em.get(nome)?.elapsed().as_secs();
        let faltam = prazo.saturating_sub(idade);
        Some(std::time::Duration::from_millis(if faltam == 0 {
            250
        } else {
            (faltam * 1_000).clamp(250, 1_000)
        }))
    }

    /// O prazo da recarga mora na fonte: zero desliga sem apagar o número do manifesto,
    /// e o teto é o do `validate`. Mudar o prazo é gesto do autor, então entra no
    /// desfazer e marca o projeto como não salvo.
    pub(crate) fn mudar_ttl(&mut self, nome: &str, segundos: u32) {
        let segundos = segundos.min(aether_core::TTL_MAXIMO);
        if self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.ttl)
            .unwrap_or(0)
            == segundos
        {
            return;
        }
        self.touch_fontes();
        if let Some(alvo) = self.project.fonte_mut(nome) {
            alvo.ttl = (segundos > 0).then_some(segundos);
        }
        self.message = if segundos == 0 {
            format!("{nome}: parada — a recarga automática desligou sem apagar o manifesto")
        } else {
            format!("{nome}: recarrega a cada {segundos} s")
        };
    }

    /// O que a fonte viva diz sobre si mesma: no ar, lida há quanto tempo, vencida,
    /// parada, ou calada porque o autor escreveu na grade. `None` é fonte sem origem —
    /// nota de exibição não se recarrega, e chip sem nada para dizer polui o painel.
    pub(crate) fn estado_da_fonte(&self, nome: &str) -> Option<(String, Tone, String)> {
        let fonte = self.project.fonte(nome)?;
        fonte.origem.as_ref()?;
        if self
            .fonte_em_voo
            .as_ref()
            .is_some_and(|(em_busca, _)| em_busca == nome)
        {
            return Some((
                "lendo…".to_string(),
                Tone::Accent,
                "a thread do conector está trabalhando; o desenho troca quando ela entregar"
                    .to_string(),
            ));
        }
        let Some(prazo) = fonte.prazo() else {
            return Some((
                "parada".to_string(),
                Tone::Neutral,
                "sem prazo: a fonte só recarrega no aperto em «buscar linhas»".to_string(),
            ));
        };
        if self.fonte_recusada.contains(nome) {
            return Some((
                "recarga calada".to_string(),
                Tone::Warn,
                "sua grade tem edições: o aperto em «buscar linhas» é que passa por cima"
                    .to_string(),
            ));
        }
        let idade = self.fonte_lida_em.get(nome)?.elapsed().as_secs();
        if idade >= u64::from(prazo) {
            return Some((
                "obsoleta".to_string(),
                Tone::Warn,
                format!(
                    "o prazo de {prazo} s venceu há {} s — «automático» só recarrega com a grade \
                     intacta",
                    idade - u64::from(prazo)
                ),
            ));
        }
        Some((
            format!("há {idade} s · vale {prazo} s"),
            Tone::Neutral,
            "recarrega sozinha quando o prazo vence, se «automático» estiver ligado".to_string(),
        ))
    }

    /// Ao trocar de projeto o que estava em voo é de outro projeto: descarta, apaga as
    /// idades e semeia a estampa das linhas do manifesto. A estampa é o retrato de
    /// partida — sem ela a recarga automática não tem como saber se a grade ainda é a do
    /// conector ou se o autor escreveu nela.
    pub(crate) fn semear_estampas(&mut self) {
        self.fonte_em_voo = None;
        self.fonte_rx = None;
        self.fonte_lida_em.clear();
        self.fonte_estampa.clear();
        self.fonte_recusada.clear();
        for fonte in &self.project.sources {
            self.fonte_estampa
                .insert(fonte.nome.clone(), estampa_da_fonte(fonte));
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

    /// Grava a fonte de volta na origem dela. Só no aperto e por cima: os exemplos do
    /// projeto são versionados, e a mensagem diz o que foi e para onde.
    ///
    /// O CSV é reescrito por inteiro; a tabela — SQLite ou ODBC — é reconciliada pela chave
    /// primária que o banco declara. A recusa que sobra é contrato do conector, não humor do
    /// IDE: o REST recebe linha pelo botão da operação declarada, não por esta grade.
    pub(crate) fn gravar_na_origem(&mut self, nome: &str) {
        let Some(origem) = self
            .project
            .fonte(nome)
            .and_then(|fonte| fonte.origem.clone())
        else {
            self.data_feed = Some((false, "escreva a origem antes de gravar".into()));
            return;
        };
        let plano = match aether_core::Conector::analisar(&origem) {
            Ok(Some(plano)) => plano,
            Ok(None) => {
                self.data_feed = Some((false, format!("a origem «{origem}» não é um conector")));
                return;
            }
            Err(erro) => {
                self.data_feed = Some((false, erro.to_string()));
                return;
            }
        };
        match plano {
            aether_core::Conector::Csv { caminho } => self.gravar_csv(nome, &caminho),
            // A tabela passa pelo ensaio antes: a parte que apaga é a única que não volta.
            // No ODBC a chave vem do catálogo do driver, e a consulta torta é recusada antes
            // de qualquer conexão — nenhuma das duas origens abre um driver à toa.
            aether_core::Conector::Sqlite { .. } | aether_core::Conector::Odbc { .. } => {
                self.ensaiar_gravacao(nome, &origem)
            }
            aether_core::Conector::Http { .. } => {
                self.data_feed = Some((
                    false,
                    "a origem REST recebe a linha pelo botão \"mandar\", com a operação declarada \
                     em \"operação de escrita\" — esta grade não vira uma fila de POSTs"
                        .into(),
                ));
            }
        }
    }

    /// O CSV é reescrito por cima. O cabeçalho do arquivo manda: reescrevê-lo calaria
    /// quem lê o CSV por fora do Aether. A escrita é temporário + `rename`, para o
    /// arquivo nunca ficar pela metade se a queda acontecer no meio.
    fn gravar_csv(&mut self, nome: &str, caminho: &str) {
        let Some(fonte) = self.project.fonte(nome) else {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        };
        let texto = fonte.para_csv();
        let esperado = texto.lines().next().unwrap_or("").to_string();
        let alvo = self.project_folder().join(caminho);
        if let Ok(atual) = std::fs::read_to_string(&alvo) {
            let primeira = atual.lines().next().unwrap_or("").trim();
            if !primeira.is_empty() && primeira != esperado {
                self.data_feed = Some((
                    false,
                    format!(
                        "o cabeçalho de {caminho} é «{primeira}» e a fonte tem «{esperado}» — \
                         nada foi reescrito"
                    ),
                ));
                return;
            }
        }
        let mut temporario = alvo.as_os_str().to_os_string();
        temporario.push(".aether-tmp");
        let temporario = std::path::PathBuf::from(temporario);
        if let Err(erro) = std::fs::write(&temporario, &texto) {
            self.data_feed = Some((
                false,
                format!("não foi possível escrever o temporário: {erro}"),
            ));
            return;
        }
        if let Err(erro) = std::fs::rename(&temporario, &alvo) {
            // O temporário é nosso: sai junto, para não sobrar arquivo no projeto.
            let _ = std::fs::remove_file(&temporario);
            self.data_feed = Some((false, format!("não foi possível trocar o arquivo: {erro}")));
            return;
        }
        let linhas = fonte.linhas.len();
        let estampa = estampa_da_fonte(fonte);
        // O arquivo passou a ser a grade: a estampa volta a bater com a origem. Sem isso
        // a recarga automática seguinte leria o que ela mesma acabou de escrever e
        // gritaria «o conector mudou» sobre edições que já estão no disco.
        self.fonte_estampa.insert(nome.to_string(), estampa);
        self.fonte_recusada.remove(nome);
        let quantas = panel::plural(linhas, "linha", "linhas");
        self.data_feed = Some((true, format!("{quantas} em {caminho}")));
        self.message = format!("{nome}: gravou {quantas} em {caminho}");
    }

    /// O que a escrita na tabela faria. Com remoção, o IDE pede confirmação mostrando a
    /// contagem; sem remoção a escrita sai direta, porque atualizar e inserir não perdem
    /// nada.
    fn ensaiar_gravacao(&mut self, nome: &str, origem: &str) {
        let Some(fonte) = self.project.fonte(nome) else {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        };
        let base = self.project_folder();
        match aether_data::ensaiar(origem, fonte, &base) {
            Err(erro) => self.data_feed = Some((false, erro)),
            Ok(plano) if plano.removidas == 0 => self.gravar_tabela(nome, origem),
            Ok(plano) => {
                self.confirm_gravar = Some((nome.to_string(), origem.to_string(), plano));
            }
        }
    }

    /// Grava na tabela. O aperto no botão "Gravar" da confirmação chega aqui depois do
    /// ensaio, e `gravar` refaz a comparação antes de escrever — o banco pode ter mudado.
    fn gravar_tabela(&mut self, nome: &str, origem: &str) {
        let Some(fonte) = self.project.fonte(nome) else {
            self.data_feed = Some((false, format!("a fonte \"{nome}\" não existe mais")));
            return;
        };
        let base = self.project_folder();
        match aether_data::gravar(origem, fonte, &base) {
            Err(erro) => self.data_feed = Some((false, erro)),
            Ok(gravacao) => {
                let estampa = estampa_da_fonte(fonte);
                // A tabela passou a ser a grade: a estampa volta a bater com a origem, e a
                // recarga automática seguinte não grita «o conector mudou» sobre o que a
                // própria escrita acabou de pôr no disco.
                self.fonte_estampa.insert(nome.to_string(), estampa);
                self.fonte_recusada.remove(nome);
                let resumo = resumo_da_gravacao(&gravacao);
                self.data_feed = Some((true, resumo.clone()));
                self.message = format!("{nome}: {resumo}");
            }
        }
    }

    /// O aperto no botão "Gravar" da confirmação.
    pub(crate) fn gravar_confirmada(&mut self) {
        let Some((nome, origem)) = self.confirm_gravar.take().map(|(n, o, _)| (n, o)) else {
            return;
        };
        self.gravar_tabela(&nome, &origem);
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

    /// O painel Dados do projeto: a lista de fontes à esquerda e, à direita, o inspetor
    /// da escolhida — colunas, origem e registros. O número se lê na linha e o campo
    /// aparece quando o autor pede: o `TDataSource` à vista, como no Delphi.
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
            self.data_operacao_de = self.data_origem_de.clone();
            self.data_operacao = selecionada
                .as_ref()
                .and_then(|nome| self.project.fonte(nome))
                .and_then(|fonte| fonte.escrita.clone())
                .unwrap_or_default();
            self.data_feed = None;
        }
        // A operação é o outro texto da mesma fonte: criar, renomear ou excluir troca a
        // seleção sem passar por `escolher_fonte`, e o rascunho não pode acompanhar.
        if self.data_operacao_de != selecionada.as_deref().unwrap_or_default() {
            self.data_operacao_de = selecionada.clone().unwrap_or_default();
            self.data_operacao = selecionada
                .as_ref()
                .and_then(|nome| self.project.fonte(nome))
                .and_then(|fonte| fonte.escrita.clone())
                .unwrap_or_default();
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
        let alterado = self.fontes_dirty;
        egui::Window::new("Fontes de dados")
            .id(egui::Id::new("data_window"))
            .default_size([900.0, 560.0])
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
                        panel::chip(
                            ui,
                            &panel::plural(quebradas.len(), "quebrada", "quebradas"),
                            Tone::Bad,
                        )
                        .on_hover_text("ligações sem fonte ou coluna no projeto");
                    }
                    if alterado {
                        panel::chip(ui, "não salvo", Tone::Warn)
                            .on_hover_text("Ctrl+S grava as fontes no manifesto do projeto");
                    }
                });
                ui.add_space(4.0);
                // A régua do vão se pinta depois: `ui.separator()` numa linha horizontal pede
                // a altura disponível e a janela cresce um tique por quadro atrás dela.
                let topo_da_linha = ui.cursor().min.y;
                let mut vão = 0.0;
                ui.horizontal_top(|ui| {
                    // ---------------- a lista: uma linha por fonte ----------------
                    ui.vertical(|ui| {
                        ui.set_width(216.0);
                        panel::section(
                            ui,
                            "fontes do projeto",
                            Some(
                                "a fonte nasce com a coluna id; o resto vem do CSV ou do conector",
                            ),
                        );
                        let escolha = selecionada.clone();
                        egui::ScrollArea::vertical()
                            // Sem salto próprio as duas áreas do painel dividem o mesmo id e
                            // o mesmo estado: a roda sobre a grade mexia na lista.
                            .id_salt(egui::Id::new("fontes_lista"))
                            .auto_shrink([false, true])
                            .max_height(300.0)
                            .show(ui, |ui| {
                                if nomes.is_empty() {
                                    panel::empty_state(ui, "Nenhuma fonte — crie a primeira.");
                                }
                                for nome in &nomes {
                                    let detalhe =
                                        self.project.fonte(nome).map_or(String::new(), |fonte| {
                                            let quantas = liga(nome, None);
                                            if fonte.campos.is_empty() {
                                                "sem coluna".to_string()
                                            } else if fonte.linhas.is_empty() {
                                                "sem registro".to_string()
                                            } else if quantas == 0 {
                                                "sem ligação".to_string()
                                            } else {
                                                panel::plural(quantas, "ligação", "ligações")
                                            }
                                        });
                                    let marcada = escolha.as_deref() == Some(nome.as_str());
                                    if panel::item(ui, nome, &detalhe, marcada).clicked() {
                                        let nome = nome.clone();
                                        self.escolher_fonte(&nome);
                                    }
                                }
                            });
                        ui.add_space(2.0);
                        if self.data_creating {
                            let (confirmou, escapou) = editor_de_nome(
                                ui,
                                egui::Id::new("fonte_nova"),
                                &mut self.data_new,
                                92.0,
                                "pedido",
                            );
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if confirmou || ui.small_button("criar").clicked() {
                                let base = self.data_new.clone();
                                self.nova_fonte(&base);
                                self.data_new.clear();
                            }
                            if escapou || ui.small_button("cancelar").clicked() {
                                self.data_creating = false;
                                self.data_new.clear();
                            }
                        } else if ui
                            .small_button("+ fonte")
                            .on_hover_text("Fonte nova com a coluna id, pronta para ligar.")
                            .clicked()
                        {
                            self.data_creating = true;
                        }
                    });
                    vão = panel::rail(ui);
                    // ---------------- o inspetor da fonte escolhida ----------------
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        let (Some(resumo), Some(nome_sel)) = (resumo.clone(), selecionada.clone())
                        else {
                            panel::empty_state(
                                ui,
                                "Escolha uma fonte na lista ou crie a primeira.",
                            );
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
                            let rotulo = if self.data_renaming {
                                "esquecer"
                            } else {
                                "renomear"
                            };
                            if ui
                                .small_button(rotulo)
                                .on_hover_text("Troca o nome em tudo que aponta para a fonte.")
                                .clicked()
                            {
                                self.data_renaming = !self.data_renaming;
                            }
                            if ui
                                .small_button("excluir")
                                .on_hover_text("Desliga quem aponta para ela antes de apagar.")
                                .clicked()
                            {
                                self.excluir_fonte(&nome_sel);
                            }
                        });
                        if self.data_renaming {
                            let (confirmou, escapou) = editor_de_nome(
                                ui,
                                egui::Id::new("fonte_renomeie"),
                                &mut self.data_rename,
                                150.0,
                                &nome_sel,
                            );
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if confirmou || ui.small_button("renomear").clicked() {
                                let para = self.data_rename.clone();
                                self.renomear_fonte(&nome_sel, &para);
                            }
                            if escapou || ui.small_button("cancelar").clicked() {
                                self.data_renaming = false;
                            }
                        }
                        // A coluna de detalhe tem teto constante: sem ele, dezoito colunas
                        // pedem mais caixa que a janela e o painel estoura a tela. O
                        // cabeçalho fica fora da área — é a régua da coluna, não conteúdo.
                        egui::ScrollArea::vertical()
                            .id_salt(egui::Id::new("fonte_inspetor"))
                            .auto_shrink([false, true])
                            .max_height(TETO_DA_COLUNA)
                            .show(ui, |ui| {
                        panel::section(ui, "colunas", None);
                        let marcada = self.data_col_sel;
                        for (i, (coluna, tipo)) in resumo.colunas.iter().enumerate() {
                            let quantas = liga(&nome_sel, Some(coluna));
                            let detalhe = if quantas == 0 {
                                tipo.clone()
                            } else {
                                format!(
                                    "{tipo} · {}",
                                    panel::plural(quantas, "ligação", "ligações")
                                )
                            };
                            if panel::item(ui, coluna, &detalhe, marcada == Some(i)).clicked() {
                                self.data_col_sel = if marcada == Some(i) { None } else { Some(i) };
                            }
                        }
                        if resumo.colunas.is_empty() {
                            panel::empty_state(ui, "Sem coluna — importe um CSV ou acrescente.");
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if self.data_adding_col {
                                let (confirmou, escapou) = editor_de_nome(
                                    ui,
                                    egui::Id::new("coluna_nova"),
                                    &mut self.data_col_nome,
                                    110.0,
                                    "total",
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
                                if confirmou || ui.small_button("adicionar").clicked() {
                                    let campo = self.data_col_nome.clone();
                                    let tipo = self.data_col_tipo;
                                    self.add_coluna(&nome_sel, &campo, tipo);
                                }
                                if escapou || ui.small_button("cancelar").clicked() {
                                    self.data_adding_col = false;
                                    self.data_col_nome.clear();
                                }
                            } else {
                                if ui
                                    .small_button("+ coluna")
                                    .on_hover_text("Coluna do desenho, do lado do id.")
                                    .clicked()
                                {
                                    self.data_adding_col = true;
                                }
                                let campo = marcada
                                    .and_then(|i| resumo.colunas.get(i))
                                    .map(|c| c.0.clone());
                                ui.add_enabled_ui(campo.is_some(), |ui| {
                                    if ui
                                        .small_button("remover")
                                        .on_hover_text(
                                            "Desliga as telas que apontam para a coluna marcada.",
                                        )
                                        .clicked()
                                        && let Some(campo) = campo
                                    {
                                        self.drop_coluna(&nome_sel, &campo);
                                    }
                                });
                            }
                        });
                        panel::section(
                            ui,
                            "origem",
                            Some(
                                "csv:dados/pedidos.csv · sqlite:loja.db#pedidos · \
                                 odbc:DSN_LOJA#pedidos · https://api/x#data.itens — no REST, \
                                 ?page=*P* anda sozinho e {Authorization: Bearer %TOKEN%} \
                                 autentica. No ODBC o driver tem que ser da mesma largura do \
                                 processo do IDE: um driver de 32 bits é invisível para um IDE \
                                 de 64 bits. Segredo fica escrito como %VAR%: o IDE expande na \
                                 hora de abrir, nunca ao gravar.",
                            ),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let campo = ui.add(
                                egui::TextEdit::singleline(&mut self.data_origem)
                                    .desired_width(340.0)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text("sqlite:loja.db#clientes"),
                            );
                            let enter =
                                campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if enter || ui.small_button("ligar").clicked() {
                                let origem = self.data_origem.clone();
                                self.ligar_conector(&nome_sel, &origem);
                            }
                            let vivo = aether_core::Conector::analisar(&self.data_origem)
                                .ok()
                                .flatten()
                                .is_some();
                            // Enquanto a thread trabalha, o botão é «lendo…»: um segundo
                            // aperto não abre outra busca — é uma por vez, sem fila.
                            let no_ar = self
                                .fonte_em_voo
                                .as_ref()
                                .is_some_and(|(em_busca, _)| *em_busca == nome_sel);
                            ui.add_enabled_ui(vivo && !no_ar, |ui| {
                                if ui
                                    .small_button(if no_ar { "lendo…" } else { "buscar linhas" })
                                    .on_hover_text(
                                        "Abre a origem agora e troca o esquema e as linhas do \
                                         desenho. O que estava lá volta no desfazer.",
                                    )
                                    .clicked()
                                {
                                    self.buscar_linhas(&nome_sel);
                                }
                            });
                            // Só aparece com origem guardada: botão cinzento em fonte sem
                            // conector é linha de controle que não faz nada. Quando a origem não
                            // é CSV nem tabela inteira o botão fica desligado e a dica diz o
                            // porquê — um SELECT é recorte e o REST é GET.
                            if let Some(origem) = self
                                .project
                                .fonte(&nome_sel)
                                .and_then(|fonte| fonte.origem.clone())
                            {
                                let declarada = self
                                    .project
                                    .fonte(&nome_sel)
                                    .and_then(|fonte| fonte.escrita.clone())
                                    .is_some();
                                let (ligado, dica) = match aether_core::Conector::analisar(&origem)
                                    .ok()
                                    .flatten()
                                {
                                    Some(aether_core::Conector::Csv { .. }) => (
                                        true,
                                        "Escreve a volta no CSV que é a origem, por cima do \
                                         arquivo da pasta do projeto.",
                                    ),
                                    Some(aether_core::Conector::Sqlite { consulta, .. })
                                        if !consulta.contains(char::is_whitespace) =>
                                    {
                                        (
                                            true,
                                            "Reconcilia a tabela com a grade pela chave primária: \
                                             atualiza o que já está lá, insere o que a fonte \
                                             trouxe e remove o que a fonte não tem — numa \
                                             transação só.",
                                        )
                                    }
                                    Some(aether_core::Conector::Sqlite { .. }) => (
                                        false,
                                        "Só tabela inteira recebe escrita: a origem é um SELECT, \
                                         e reconciliar um recorte apagaria o que o WHERE escondeu.",
                                    ),
                                    Some(aether_core::Conector::Http { .. }) => (
                                        false,
                                        if declarada {
                                            "A volta para a API é linha por linha: abra a linha e \
                                             aperte \"mandar\". Este botão reescreve arquivos, não \
                                             chama servidores."
                                        } else {
                                            "O REST é GET: declare a operação de escrita logo \
                                             abaixo e mande a linha pelo botão dela."
                                        },
                                    ),
                                    Some(aether_core::Conector::Odbc { consulta, .. })
                                        if !consulta.contains(char::is_whitespace) =>
                                    {
                                        (
                                            true,
                                            "Reconcilia a tabela com a grade pela chave primária que \
                                             o catálogo do driver devolve: atualiza o que já está \
                                             lá, insere o que a fonte trouxe e remove o que a fonte \
                                             não tem — numa transação só.",
                                        )
                                    }
                                    Some(aether_core::Conector::Odbc { .. }) => (
                                        false,
                                        "Só tabela inteira recebe escrita: a origem é uma consulta, \
                                         e reconciliar um recorte apagaria o que o WHERE escondeu.",
                                    ),
                                    None => (
                                        false,
                                        "A origem não é um conector que o Aether abra.",
                                    ),
                                };
                                ui.add_enabled_ui(ligado, |ui| {
                                    if ui
                                        .small_button("gravar na origem")
                                        .on_hover_text(dica)
                                        .clicked()
                                    {
                                        self.gravar_na_origem(&nome_sel);
                                    }
                                });
                            }
                        });
                        // A volta em REST mora aqui embaixo porque o endereço é uma escolha do
                        // autor, não adivinhação do IDE: verbo e caminho escritos no manifesto.
                        // Só aparece em origem REST — campo morto nas fontes de arquivo polui.
                        let rest = self
                            .project
                            .fonte(&nome_sel)
                            .and_then(|fonte| fonte.origem.clone())
                            .is_some_and(|origem| {
                                matches!(
                                    aether_core::Conector::analisar(&origem).ok().flatten(),
                                    Some(aether_core::Conector::Http { .. })
                                )
                            });
                        if rest {
                            panel::section(
                                ui,
                                "operação de escrita",
                                Some(
                                    "PUT https://api/acme/pedidos/{id} — um registro por aperto, \
                                     como o Post do TDataSource. {campo} é coluna da fonte e vai \
                                     preenchido no endereço; o corpo é a linha sem as células \
                                     vazias. DELETE não manda corpo. Vazio deixa a fonte só de \
                                     leitura. A operação tem que ficar na mesma casa da origem: \
                                     o acesso declarado nela nunca sai para outro servidor.",
                                ),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let campo = ui.add(
                                    egui::TextEdit::singleline(&mut self.data_operacao)
                                        .desired_width(340.0)
                                        .font(egui::TextStyle::Monospace)
                                        .hint_text("PATCH https://api/acme/pedidos/{id}"),
                                );
                                let enter =
                                    campo.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter || ui.small_button("declarar").clicked() {
                                    let texto = self.data_operacao.clone();
                                    self.ligar_operacao(&nome_sel, &texto);
                                }
                                if !self.data_operacao.trim().is_empty()
                                    && ui
                                        .small_button("só leitura")
                                        .on_hover_text(
                                            "Tira a operação do manifesto: a fonte volta a ser \
                                             lida e nada é mandado para a API.",
                                        )
                                        .clicked()
                                {
                                    self.ligar_operacao(&nome_sel, "");
                                }
                            });
                            // O retrato do que ficou declarado, com o segredo como foi escrito.
                            if let Some((operacao, _)) = self.escrita_pronta(&nome_sel) {
                                let colunas = operacao
                                    .marcadores()
                                    .into_iter()
                                    .map(|c| format!("{{{c}}}"))
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let faltando = operacao
                                    .variaveis()
                                    .into_iter()
                                    .filter(|var| std::env::var_os(var).is_none())
                                    .collect::<Vec<_>>();
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    panel::chip(ui, &operacao.escrever(), Tone::Neutral);
                                    if !colunas.is_empty() {
                                        ui.label(
                                            egui::RichText::new(format!("linha entra em {colunas}"))
                                                .size(11.0)
                                                .weak(),
                                        );
                                    }
                                    if !faltando.is_empty() {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "faltam no ambiente: {}",
                                                faltando.join(", ")
                                            ))
                                            .size(11.0)
                                            .color(panel::WARN),
                                        )
                                        .on_hover_text(
                                            "O nome é o que falta — o valor fica no ambiente e só é \
                                             lido na hora de mandar.",
                                        );
                                    }
                                });
                            }
                        }
                        // O prazo só tem o que recarregar com origem: fonte sem conector é
                        // nota de exibição, e linha de controle que não faz nada polui.
                        if self
                            .project
                            .fonte(&nome_sel)
                            .is_some_and(|fonte| fonte.origem.is_some())
                        {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(egui::RichText::new("prazo da recarga").size(11.0).weak());
                                let antes = self
                                    .project
                                    .fonte(&nome_sel)
                                    .and_then(|fonte| fonte.ttl)
                                    .unwrap_or(0);
                                let mut depois = antes;
                                ui.add(
                                    egui::DragValue::new(&mut depois)
                                        .range(0.0..=aether_core::TTL_MAXIMO as f64)
                                        .speed(1.0)
                                        .fixed_decimals(0)
                                        .suffix(" s"),
                                )
                                .on_hover_text(
                                    "Quantos segundos uma leitura do conector vale. Zero desliga \
                                     a recarga sem apagar o número do manifesto; o teto é \
                                     86 400 s.",
                                );
                                if depois != antes {
                                    self.mudar_ttl(&nome_sel, depois);
                                }
                                ui.checkbox(&mut self.auto_busca, "automático").on_hover_text(
                                    "Recarrega a fonte na frente do painel quando o prazo vence. \
                                     Desligado, o prazo só avisa que a fonte está velha.",
                                );
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.add(
                                egui::TextEdit::singleline(&mut self.data_csv)
                                    .desired_width(228.0)
                                    .hint_text("dados/pedidos.csv"),
                            );
                            let tem_arquivo = !self.data_csv.trim().is_empty();
                            ui.add_enabled_ui(tem_arquivo, |ui| {
                                if ui
                                    .small_button("importar")
                                    .on_hover_text(
                                        "O cabeçalho dá as colunas e os valores dão os tipos; o \
                                         caminho vira a origem da fonte.",
                                    )
                                    .clicked()
                                {
                                    let caminho = self.data_csv.trim().to_string();
                                    self.importar_csv(&nome_sel, &caminho);
                                }
                                if ui
                                    .small_button("exportar")
                                    .on_hover_text("Escreve a fonte como CSV no caminho acima.")
                                    .clicked()
                                {
                                    let caminho = self.data_csv.trim().to_string();
                                    self.exportar_csv(&nome_sel, &caminho);
                                }
                            });
                        });
                        // O estado da fonte viva e o último gesto do painel dividem a linha:
                        // chip que não diz nada polui, e duas linhas para uma frase enfileira.
                        let estado = self.estado_da_fonte(&nome_sel);
                        if estado.is_some() || self.data_feed.is_some() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if let Some((rotulo, tom, dica)) = estado {
                                    panel::chip(ui, &rotulo, tom).on_hover_text(dica);
                                }
                                if let Some((ok, texto)) = self.data_feed.clone() {
                                    panel::chip(
                                        ui,
                                        if ok { "feito" } else { "erro" },
                                        if ok { Tone::Accent } else { Tone::Bad },
                                    );
                                    ui.label(egui::RichText::new(texto).size(11.0).color(if ok {
                                        ACCENT
                                    } else {
                                        panel::BAD
                                    }));
                                }
                            });
                        }
                        if let Some(motivo) = self.conector_aviso(&nome_sel) {
                            panel::chip(ui, "origem não abre", Tone::Warn).on_hover_text(motivo);
                        }
                        let dica = if resumo.linhas == 0 {
                            "nada registrado ainda"
                        } else {
                            "clique a linha para digitar nela — gravar escreve no projeto; a grade \
                             pinta só as linhas da tela e o resto vem rolando"
                        };
                        panel::section(ui, "registros", Some(dica));
                        let colunas = resumo.colunas.len().max(1) as f32;
                        // Com mais linhas que a caixa cabe, a barra vertical come o canto
                        // direito da grade: a régua desconta ela para a última coluna não
                        // terminar embaixo do cursor.
                        let altura = panel::LINE_H + 2.0;
                        let barra = if resumo.linhas as f32 * altura > 220.0 {
                            ui.spacing().scroll.allocated_width()
                        } else {
                            0.0
                        };
                        let sobra =
                            (ui.available_width() - 34.0 - barra - (colunas + 1.0) * 6.0).max(0.0);
                        let largura = (sobra / colunas).clamp(56.0, 220.0);
                        let edicao = self.data_edit.clone();
                        // O cabeçalho fica fora da área rolável de linhas: com a régua
                        // sempre à vista, a linha de baixo continua se lendo pela coluna
                        // certa. Os dois juntos moram num rolo horizontal só da grade — é
                        // ela que pede mais largura que a coluna, e sem recorte dezoito
                        // colunas esticam a janela inteira.
                        egui::ScrollArea::horizontal()
                            .id_salt(egui::Id::new(("grade_largura", nome_sel.as_str())))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::new(6.0, 0.0);
                            panel::cell(ui, "#", 34.0, true);
                            for (coluna, _) in &resumo.colunas {
                                panel::cell(ui, coluna, largura, true);
                            }
                        });
                        egui::ScrollArea::vertical()
                            // O salto leva o nome da fonte: trocar de fonte devolve a grade ao
                            // começo e a roda mexe nela, não no painel em volta.
                            .id_salt(egui::Id::new(("grade_fontes", nome_sel.as_str())))
                            .auto_shrink([false, true])
                            .max_height(220.0)
                            .show_rows(ui, altura, resumo.linhas, |ui, visiveis| {
                                if visiveis.is_empty() {
                                    panel::empty_state(
                                        ui,
                                        "Nenhum registro — + linha ou importar CSV.",
                                    );
                                    return;
                                }
                                // Só o recorte vira texto: um projeto com 5.000 registros
                                // pinta ~10 linhas por quadro, não 5.000.
                                let pintadas: Vec<Vec<String>> = self
                                    .project
                                    .fonte(&nome_sel)
                                    .map(|fonte| {
                                        fonte.linhas[visiveis.clone()]
                                            .iter()
                                            .map(|l| {
                                                l.iter().map(DataValue::texto_exibicao).collect()
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                for (folha, linha) in pintadas.iter().enumerate() {
                                    let i = visiveis.start + folha;
                                    let editando = edicao
                                        .as_ref()
                                        .is_some_and(|(f, idx)| *idx == i && f == &nome_sel);
                                    let resposta = panel::line_row(ui, editando, |ui| {
                                        panel::cell(ui, &(i + 1).to_string(), 34.0, false);
                                        if editando {
                                            for celula in self.data_edit_row.iter_mut() {
                                                panel::cell_editor(ui, celula, largura);
                                            }
                                        } else {
                                            for celula in linha {
                                                panel::cell(
                                                    ui,
                                                    if celula.is_empty() {
                                                        "—"
                                                    } else {
                                                        celula.as_str()
                                                    },
                                                    largura,
                                                    false,
                                                );
                                            }
                                        }
                                    });
                                    if resposta.clicked() && !editando {
                                        self.editar_linha(&nome_sel, i);
                                    }
                                }
                            });
                            });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui
                                .small_button("+ linha")
                                .on_hover_text("Registro em branco no fim, como o Append.")
                                .clicked()
                            {
                                self.acrescentar_linha(&nome_sel);
                            }
                            let editando = edicao
                                .as_ref()
                                .is_some_and(|(f, idx)| f == &nome_sel && *idx < resumo.linhas);
                            let indice = edicao.filter(|(f, _)| f == &nome_sel).map(|(_, i)| i);
                            let tem_operacao = self.escrita_pronta(&nome_sel).is_some();
                            ui.add_enabled_ui(editando, |ui| {
                                if ui
                                    .small_button("gravar")
                                    .on_hover_text(
                                        "Aplica o texto digitado pelo tipo de cada coluna.",
                                    )
                                    .clicked()
                                {
                                    self.aplicar_linha();
                                }
                                if ui.small_button("cancelar").clicked() {
                                    self.data_edit = None;
                                    self.data_edit_row.clear();
                                }
                                if ui
                                    .small_button("apagar")
                                    .on_hover_text("Tira o registro marcado do projeto.")
                                    .clicked()
                                    && let Some(i) = indice
                                {
                                    self.drop_linha(&nome_sel, i);
                                }
                                // A volta em REST é por linha e no aperto: mandar a grade inteira
                                // criaria a mesma linha tantas vezes quanto registros ela tem.
                                if tem_operacao
                                    && let Some(i) = indice
                                    && ui
                                        .small_button("mandar")
                                        .on_hover_text(
                                            "Manda a linha marcada pela operação declarada. Mostra o \
                                             pedido antes, com o %VAR% intacto. O texto digitado e \
                                             ainda não gravado na grade não sai.",
                                        )
                                        .clicked()
                                {
                                    self.preparar_escrita(&nome_sel, i);
                                }
                            });
                        });
                        if !quebradas.is_empty() {
                            panel::section(
                                ui,
                                "ligações quebradas",
                                Some("clica na linha para selecionar o componente na tela"),
                            );
                            // O achado também é lista: sem recorte, os 200 itens viravam 200
                            // rótulos pintados em cada quadro. A caixa mostra cinco e o
                            // resto vem rolando.
                            let total = quebradas.len();
                            egui::ScrollArea::vertical()
                                .id_salt(egui::Id::new("ligacoes_quebradas"))
                                .auto_shrink([false, true])
                                .max_height(120.0)
                                .show_rows(ui, panel::LINE_H + 2.0, total, |ui, visiveis| {
                                    for linha in &quebradas[visiveis] {
                                        let alvo = linha.flow.component.clone();
                                        let detalhe = format!(
                                            "{}.{} · tela {}",
                                            linha.flow.bind.fonte,
                                            linha.flow.bind.campo,
                                            linha.screen
                                        );
                                        let nome = if alvo.is_empty() {
                                            "componente sem nome"
                                        } else {
                                            &alvo
                                        };
                                        if panel::item(ui, nome, &detalhe, false).clicked() {
                                            self.select_by_name(&alvo);
                                        }
                                    }
                                });
                        }
                            });
                    });
                });
                panel::rail_line(ui, vão, topo_da_linha, ui.cursor().min.y);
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

/// Por que a operação não cabe nesta fonte, em uma frase — ou `None`, que é o caso de sempre:
/// operação nenhuma declarada. É o `ligar` do painel, não o auditor do build: o autor precisa
/// ouvir a recusa no aperto que deu, com a coluna que falta nomeada.
fn conferir_operacao(
    fonte: &DataSource,
    operacao: Option<&aether_core::Operacao>,
) -> Option<String> {
    let operacao = operacao?;
    let Some(origem) = fonte.origem.as_deref() else {
        return Some(format!(
            "ligue uma origem REST em «{}» antes de declarar a operação {}",
            fonte.nome,
            operacao.escrever()
        ));
    };
    if !matches!(
        aether_core::Conector::analisar(origem).ok().flatten(),
        Some(aether_core::Conector::Http { .. })
    ) {
        return Some(format!(
            "a origem «{origem}» não é REST — {} só faz sentido em endereço com verbo",
            operacao.escrever()
        ));
    }
    let faltando = operacao
        .marcadores()
        .into_iter()
        .filter(|campo| fonte.field_index(campo).is_none())
        .collect::<Vec<_>>();
    (!faltando.is_empty()).then(|| {
        let colunas = fonte
            .campos
            .iter()
            .map(|c| c.nome.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "a operação pede {} e a fonte «{}» não tem essa coluna — as colunas são {colunas}",
            faltando
                .iter()
                .map(|c| format!("{{{c}}}"))
                .collect::<Vec<_>>()
                .join(", "),
            fonte.nome
        )
    })
}

/// O que a escrita na tabela deixou, numa frase que cabe na barra do painel. As três
/// contagens só entram quando são não-zero, para "0 linhas removidas" não gritar.
fn resumo_da_gravacao(gravacao: &aether_data::Gravacao) -> String {
    let total = gravacao.atualizadas + gravacao.inseridas + gravacao.removidas;
    if total == 0 {
        return format!("nada mudou em {}", gravacao.tabela);
    }
    let mut partes = Vec::new();
    for (quantas, singular, plural) in [
        (
            gravacao.atualizadas,
            "linha atualizada",
            "linhas atualizadas",
        ),
        (gravacao.inseridas, "linha inserida", "linhas inseridas"),
        (gravacao.removidas, "linha removida", "linhas removidas"),
    ] {
        if quantas == 0 {
            continue;
        }
        partes.push(if quantas == 1 {
            format!("{quantas} {singular}")
        } else {
            format!("{quantas} {plural}")
        });
    }
    format!("{} em {}", partes.join(", "), gravacao.tabela)
}

/// O retrato das linhas e do esquema de uma fonte, serializado com o mesmo `ron` do
/// manifesto. É a prova de que a grade ainda é a do conector: se o autor editou uma
/// célula ou o esquema mudou, o texto muda e a recarga automática se recusa.
fn estampa_da_fonte(fonte: &DataSource) -> String {
    ron::ser::to_string(&(fonte.campos.as_slice(), fonte.linhas.as_slice()))
        .unwrap_or_else(|_| String::from("sem estampa"))
}

/// O campo que abre sob demanda entra com o cursor dentro e o Enter confirma — mas só
/// pede o foco quando ninguém tem: arrancar o foco do campo ao lado seria pior do que
/// o clique a mais.
fn editor_de_nome(
    ui: &mut egui::Ui,
    selo: egui::Id,
    texto: &mut String,
    largura: f32,
    dica: &str,
) -> (bool, bool) {
    if ui.memory(|mem| mem.focused().is_none()) {
        ui.memory_mut(|mem| mem.request_focus(selo));
    }
    let campo = ui.add(
        egui::TextEdit::singleline(texto)
            .id(selo)
            .desired_width(largura)
            .hint_text(dica),
    );
    let confirmou = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let escapou = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    (confirmou, escapou)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Duas fontes com esquema e registros, sem tocar em disco: o bastante para o
    /// inspetor trocar de fonte, de coluna e de linha num quadro só.
    fn painel_com_duas_fontes() -> AetherIde {
        AetherIde {
            project_path: "loja/loja.aetherproj".into(),
            screen_active: "TelaPrincipal".into(),
            doc: DesignDocument::new("TelaPrincipal"),
            project: AppProject {
                name: "loja".into(),
                sources: vec![
                    DataSource::new("clientes")
                        .with_field("id", FieldType::Inteiro)
                        .with_field("nome", FieldType::Texto)
                        .with_origem("csv:clientes.csv"),
                    DataSource::new("pedidos")
                        .with_field("id", FieldType::Inteiro)
                        .with_origem("csv:pedidos.csv"),
                ],
                ..AppProject::new("loja")
            },
            data_window: true,
            data_selected: Some("clientes".into()),
            data_rename: "clientes".into(),
            data_origem: "csv:clientes.csv".into(),
            data_origem_de: "clientes".into(),
            ..Default::default()
        }
    }

    #[test]
    fn trocar_de_fonte_leva_o_inspetor_junto() {
        let mut app = painel_com_duas_fontes();
        app.acrescentar_linha("clientes");
        app.data_col_sel = Some(0);
        app.data_adding_col = true;
        app.data_renaming = true;
        app.data_feed = Some((true, "12 linhas de clientes.csv".into()));

        app.escolher_fonte("pedidos");

        assert_eq!(app.data_selected.as_deref(), Some("pedidos"));
        assert_eq!(
            app.data_origem, "csv:pedidos.csv",
            "o campo de origem passa a mostrar o da fonte escolhida"
        );
        assert_eq!(app.data_origem_de, "pedidos");
        app.data_origem = "csv:novos.csv".into();
        app.escolher_fonte("pedidos");
        assert_eq!(
            app.data_origem, "csv:novos.csv",
            "bater de novo na mesma fonte não descarta o que o autor digitou"
        );

        app.acrescentar_linha("pedidos");
        app.data_col_sel = Some(1);
        app.data_adding_col = true;
        app.data_renaming = true;
        app.data_feed = Some((true, "12 linhas de pedidos.csv".into()));
        app.escolher_fonte("clientes");
        assert_eq!(
            app.data_origem, "csv:clientes.csv",
            "o campo de origem segue a fonte escolhida até o fim"
        );
        assert!(
            app.data_feed.is_none(),
            "a resposta da busca anterior continua pendurada na fonte nova"
        );
        assert!(
            app.data_edit.is_none()
                && app.data_col_sel.is_none()
                && !app.data_adding_col
                && !app.data_renaming,
            "nenhum editor aberto na fonte anterior sobrevive à troca"
        );
    }

    /// A régua do painel, medida no quadro e não no olho: a janela não cresce atrás do
    /// conteúdo, nada pinta por fora dela e o conjunto cabe na caixa pedida. Foi assim que
    /// se pegou o `ui.separator()` do vão — ele pedia a altura disponível e a janela
    /// engordava trinta pixels por quadro até sair da tela.
    #[test]
    fn o_painel_nao_cresce_nem_vaza_da_janela() {
        let ctx = egui::Context::default();
        let mut app = painel_com_duas_fontes();
        app.acrescentar_linha("clientes");
        app.data_feed = Some((false, "csv não encontrado: clientes.csv".into()));
        app.data_creating = true;
        app.data_renaming = true;
        app.data_adding_col = true;
        app.data_col_sel = Some(1);
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut medidas = Vec::new();
        for quadro in 0..6 {
            let saida = ctx.run(entrada.clone(), |ctx| {
                app.quadro = quadro;
                app.show_data_window(ctx);
            });
            // O primeiro quadro de um Context novo só reserva as caixas, sem pintar
            // nenhuma: a régua começa no quadro em que há janela e exige que ela apareça
            // antes do quadro 3, senão não há o que medir.
            let Some(janela) = moldura_da_janela(&saida.shapes) else {
                assert!(quadro < 2, "o painel nunca pintou a janela");
                continue;
            };
            let borda = saida.shapes.iter().fold(egui::Rect::NOTHING, |b, forma| {
                b.union(caixa_do_painel(forma))
            });
            medidas.push((janela, borda));
        }
        assert!(
            medidas.len() >= 4,
            "o painel pintou a janela em {} quadros de 6: a régua não tem o que medir",
            medidas.len()
        );
        let (janela, borda) = medidas[medidas.len() - 1];
        assert!(borda.is_positive(), "o painel não pintou conteúdo");
        for (quadro, (caixa, _)) in medidas.iter().enumerate().skip(1) {
            assert_eq!(
                *caixa, janela,
                "a janela mudou de tamanho sozinha no quadro {quadro}: {caixa:?} contra {janela:?}"
            );
        }
        assert!(
            janela.width() <= 900.0 + 16.0 && janela.height() <= 560.0 + 16.0,
            "o painel estourou a caixa que ele mesmo pede: {janela:?}"
        );
        assert!(
            borda.min.x >= janela.min.x - 1.0 && borda.max.x <= janela.max.x + 1.0,
            "o painel vazou pelas laterais: {borda:?} dentro de {janela:?}"
        );
        assert!(
            borda.min.y >= janela.min.y - 1.0 && borda.max.y <= janela.max.y + 1.0,
            "o painel vazou pela borda: {borda:?} dentro de {janela:?}"
        );
    }

    /// Dezoito colunas é o projeto que estoura a caixa: cada coluna é uma linha da
    /// lista e, sem teto, a coluna de detalhe cresce um tique por quadro e empurra a
    /// janela para fora da tela. A régua é a janela que o painel pede (900×560).
    #[test]
    fn o_painel_nao_passa_da_caixa_com_muitas_colunas() {
        let ctx = egui::Context::default();
        let mut app = painel_com_duas_fontes();
        for i in 0..18 {
            app.add_coluna("clientes", &format!("coluna{i}"), FieldType::Inteiro);
        }
        for _ in 0..6 {
            app.acrescentar_linha("clientes");
        }
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut medidas = Vec::new();
        for quadro in 0..6 {
            let saida = ctx.run(entrada.clone(), |ctx| {
                app.quadro = quadro;
                app.show_data_window(ctx);
            });
            let Some(janela) = moldura_da_janela(&saida.shapes) else {
                assert!(quadro < 2, "o painel nunca pintou a janela");
                continue;
            };
            let borda = saida.shapes.iter().fold(egui::Rect::NOTHING, |b, forma| {
                b.union(caixa_do_painel(forma))
            });
            medidas.push((janela, borda));
        }
        assert!(
            medidas.len() >= 4,
            "o painel pintou a janela em {} quadros de 6: a régua não tem o que medir",
            medidas.len()
        );
        let (janela, borda) = medidas[medidas.len() - 1];
        assert!(borda.is_positive(), "o painel não pintou conteúdo");
        for (quadro, (caixa, _)) in medidas.iter().enumerate().skip(1) {
            assert_eq!(
                *caixa, janela,
                "a janela mudou de tamanho sozinha no quadro {quadro}: {caixa:?} contra {janela:?}"
            );
        }
        assert!(
            janela.width() <= 900.0 + 16.0 && janela.height() <= 560.0 + 16.0,
            "dezoito colunas não podem estourar a caixa que o painel pede: {janela:?}"
        );
        assert!(
            borda.min.y >= janela.min.y - 1.0 && borda.max.y <= janela.max.y + 1.0,
            "o painel vazou pela borda com dezoito colunas: {borda:?} dentro de {janela:?}"
        );
    }

    /// A grade é virtualizada: com 5.000 registros ela pinta só as linhas da tela e o rolo
    /// chega no último. O resumo antigo copiava os primeiros 40 para o painel, então o
    /// resto dos registros não existia para o autor — nem rolando.
    #[test]
    fn a_grade_pinta_a_tela_e_chega_no_ultimo_registro() {
        let mut app = painel_com_duas_fontes();
        let fonte = app
            .project
            .fonte_mut("clientes")
            .expect("a fonte do teste existe");
        fonte.linhas.extend(
            (1..=5_000i64).map(|i| vec![DataValue::Inteiro(i), DataValue::texto(&format!("r{i}"))]),
        );

        let ctx = egui::Context::default();
        let mut entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut âncora = None;
        let mut chegou = false;
        for quadro in 0..10 {
            entrada.events = Vec::new();
            if let Some(ponto) = âncora {
                entrada.events.push(egui::Event::PointerMoved(ponto));
            }
            if quadro >= 2 {
                entrada.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -40_000.0),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let saida = ctx.run(entrada.clone(), |ctx| {
                app.quadro = quadro;
                app.show_data_window(ctx);
            });
            let marcadas = registros_da_grade(&saida.shapes);
            if quadro == 1 {
                âncora = marcadas
                    .iter()
                    .find(|(texto, _)| texto == "r1")
                    .map(|(_, caixa)| caixa.center());
            }
            assert!(
                marcadas.len() <= 20,
                "a grade pintou {} de 5.000 registros no quadro {quadro}: ela não recorta a tela",
                marcadas.len()
            );
            chegou |= marcadas.iter().any(|(texto, _)| texto == "r5000");
        }
        assert!(
            âncora.is_some(),
            "a grade não pintou o primeiro registro — sem âncora não há onde rolar"
        );
        assert!(
            chegou,
            "rolar sobre a grade nunca revelou o último registro de 5.000"
        );
    }

    /// O quadro de ligações é lista como a grade: 200 achados se recortam na caixa, a
    /// janela não cresce sozinha atrás deles e nada pinta fora dela.
    #[test]
    fn as_ligacoes_quebradas_se_recortam_na_caixa() {
        let mut app = painel_com_duas_fontes();
        app.data_refresh = u64::MAX; // o snapshot é do teste, não do documento
        app.data_snapshot = (0..200)
            .map(|i| BindRow {
                screen: "TelaPrincipal".into(),
                flow: aether_core::BindFlow {
                    component: format!("Campo{i}"),
                    bind: aether_core::DataBind {
                        fonte: "clientes".into(),
                        campo: "sumido".into(),
                    },
                },
                quebrado: true,
            })
            .collect();
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut medidas: Vec<(egui::Rect, egui::Rect, usize)> = Vec::new();
        for quadro in 0..5 {
            let saida = ctx.run(entrada.clone(), |ctx| {
                app.quadro = quadro;
                app.show_data_window(ctx);
            });
            // Os primeiros quadros de um Context novo só reservam as caixas.
            if let Some(caixa) = moldura_da_janela(&saida.shapes) {
                let borda = saida.shapes.iter().fold(egui::Rect::NOTHING, |b, forma| {
                    b.union(caixa_do_painel(forma))
                });
                medidas.push((caixa, borda, nomes_pintados(&saida.shapes, "Campo").len()));
            }
        }
        assert!(
            medidas.len() >= 3,
            "o painel pintou a janela em {} quadros de 5: a régua não tem o que medir",
            medidas.len()
        );
        let (janela, _, pintadas) = medidas[medidas.len() - 1];
        assert!(
            pintadas > 0 && pintadas <= 12,
            "o quadro de ligações pintou {pintadas} de 200 achados: não recorta a tela"
        );
        for (_, (caixa, borda, _)) in medidas.iter().enumerate().skip(1) {
            assert_eq!(
                *caixa, janela,
                "a janela mudou de tamanho sozinha com 200 ligações: {caixa:?} contra {janela:?}"
            );
            assert!(
                borda.max.y <= janela.max.y + 1.0 && borda.min.y >= janela.min.y - 1.0,
                "o quadro vazou pela borda da janela: {borda:?} dentro de {janela:?}"
            );
        }
    }

    /// Os rótulos pintados que começam com `prefixo`.
    fn nomes_pintados(formas: &[egui::epaint::ClippedShape], prefixo: &str) -> Vec<String> {
        let mut achados = Vec::new();
        for forma in formas {
            textos_pintados(&forma.shape, &mut |texto, _| {
                if texto.starts_with(prefixo) {
                    achados.push(texto.to_string());
                }
            });
        }
        achados
    }

    /// Os rótulos `r<N>` que a grade mostrou, com a caixa de cada um.
    fn registros_da_grade(formas: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        let mut achados = Vec::new();
        for forma in formas {
            textos_pintados(&forma.shape, &mut |texto, caixa| {
                let corpo = texto.strip_prefix('r').unwrap_or("");
                if !corpo.is_empty() && corpo.bytes().all(|b| b.is_ascii_digit()) {
                    achados.push((texto.to_string(), *caixa));
                }
            });
        }
        achados
    }

    /// Percorre o texto pintado, descendo nas listas aninhadas.
    fn textos_pintados(forma: &egui::Shape, visita: &mut impl FnMut(&str, &egui::Rect)) {
        match forma {
            egui::Shape::Text(t) => visita(
                t.galley.text(),
                &egui::Rect::from_min_size(t.pos, t.galley.size()),
            ),
            egui::Shape::Vec(lista) => {
                for s in lista {
                    textos_pintados(s, visita);
                }
            }
            _ => {}
        }
    }

    /// A Window é a maior caixa sem sombra do quadro.
    fn moldura_da_janela(formas: &[egui::epaint::ClippedShape]) -> Option<egui::Rect> {
        let mut maior: Option<egui::Rect> = None;
        for forma in formas {
            caixas_pintadas(&forma.shape, &mut |caixa| {
                let área = caixa.width() * caixa.height();
                if maior.is_none_or(|m| área > m.width() * m.height()) {
                    maior = Some(*caixa);
                }
            });
        }
        maior
    }

    /// Percorre as caixas pintadas de uma forma, deixando a sombra borrada de fora: ela é
    /// desenhada fora da janela de propósito e não é conteúdo.
    fn caixas_pintadas(forma: &egui::Shape, visita: &mut impl FnMut(&egui::Rect)) {
        match forma {
            egui::Shape::Rect(r) if r.blur_width == 0.0 => visita(&r.rect),
            egui::Shape::Rect(_) => {}
            egui::Shape::Vec(lista) => {
                for s in lista {
                    caixas_pintadas(s, visita);
                }
            }
            _ => {}
        }
    }

    /// A caixa que de fato aparece na tela, sem a sombra da janela. O recorte do
    /// `ScrollArea` manda: sem ele a régua mede o conteúdo que rola por baixo da borda e
    /// chama de vazamento o que a tela esconde — e um `egui::Window` não recorta o
    /// próprio conteúdo.
    fn caixa_do_painel(forma: &egui::epaint::ClippedShape) -> egui::Rect {
        caixa_visivel(&forma.shape).intersect(forma.clip_rect)
    }

    fn caixa_visivel(forma: &egui::Shape) -> egui::Rect {
        match forma {
            egui::Shape::Rect(r) if r.blur_width > 0.0 => egui::Rect::NOTHING,
            egui::Shape::Vec(lista) => lista
                .iter()
                .fold(egui::Rect::NOTHING, |b, s| b.union(caixa_visivel(s))),
            other => other.visual_bounding_rect(),
        }
    }

    /// Todo texto pintado no quadro, na ordem em que apareceu.
    fn frases_pintadas(formas: &[egui::epaint::ClippedShape]) -> Vec<String> {
        let mut frases = Vec::new();
        for forma in formas {
            textos_pintados(&forma.shape, &mut |texto, _| frases.push(texto.to_string()));
        }
        frases
    }

    /// Um quadro do painel já pintado: o primeiro quadro de um `Context` novo só reserva
    /// as caixas, sem pintar texto nenhum, então o helper roda até haver o que ler.
    fn pintar_um_quadro(app: &mut AetherIde, quadro: u64) -> egui::FullOutput {
        let ctx = egui::Context::default();
        let entrada = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut saida = ctx.run(entrada.clone(), |ctx| {
            app.quadro = quadro;
            app.show_data_window(ctx);
        });
        for _ in 1..6 {
            if !frases_pintadas(&saida.shapes).is_empty() {
                break;
            }
            saida = ctx.run(entrada.clone(), |ctx| {
                app.quadro = quadro;
                app.show_data_window(ctx);
            });
        }
        saida
    }

    /// O chip da idade se lê no painel: fonte viva diz há quanto tempo foi lida e por
    /// quanto tempo vale; vencido o prazo, diz «obsoleta» em vez de manter a mentira.
    #[test]
    fn o_painel_mostra_a_idade_da_busca() {
        let mut app = painel_com_duas_fontes();
        app.data_refresh = u64::MAX;
        app.project.fonte_mut("clientes").unwrap().ttl = Some(30);
        app.fonte_lida_em
            .insert("clientes".into(), std::time::Instant::now());
        let frases = frases_pintadas(&pintar_um_quadro(&mut app, 0).shapes);
        assert!(
            frases.iter().any(|t| t.contains("há 0 s · vale 30 s")),
            "o chip da idade não apareceu no painel: {frases:?}"
        );
        assert!(
            !frases.iter().any(|t| t.contains("obsoleta")),
            "fonte lida neste instante não é obsoleta: {frases:?}"
        );
        // Um segundo é prazo suficiente para vencer de verdade: o relógio é o mesmo que
        // o painel lê, e o teste não precisa de um Instant no passado.
        app.project.fonte_mut("clientes").unwrap().ttl = Some(1);
        app.fonte_lida_em
            .insert("clientes".into(), std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(1_200));
        let frases = frases_pintadas(&pintar_um_quadro(&mut app, 1).shapes);
        assert!(
            frases.iter().any(|t| t.contains("obsoleta")),
            "prazo vencido tem de dizer «obsoleta»: {frases:?}"
        );
    }

    /// A estampa é a prova de que a grade ainda é a do conector: com o autor escrevendo
    /// nela, a recarga automática se cala; o aperto no botão é que passa por cima.
    #[test]
    fn auto_recarga_nao_amassa_edicao_do_autor() {
        let mut app = painel_com_duas_fontes();
        app.project.fonte_mut("clientes").unwrap().ttl = Some(30);
        app.semear_estampas();
        app.project
            .fonte_mut("clientes")
            .unwrap()
            .push_bruto(&["1", "douglas"]);
        let conector = || Ok(DataSource::new("clientes").with_field("id", FieldType::Inteiro));
        app.aplicar_busca(RetornoBusca {
            nome: "clientes".into(),
            origem: "csv:clientes.csv".into(),
            auto: true,
            resultado: conector(),
        });
        assert_eq!(
            app.project.fonte("clientes").unwrap().linhas.len(),
            1,
            "a linha que o autor escreveu fica onde está"
        );
        assert!(
            app.fonte_recusada.contains("clientes"),
            "a recarga automática se cala nesta fonte"
        );
        app.aplicar_busca(RetornoBusca {
            nome: "clientes".into(),
            origem: "csv:clientes.csv".into(),
            auto: false,
            resultado: conector(),
        });
        assert_eq!(
            app.project.fonte("clientes").unwrap().linhas.len(),
            0,
            "o aperto no botão é que passa por cima"
        );
        assert!(
            !app.fonte_recusada.contains("clientes"),
            "o silêncio acaba quando o autor pede a recarga"
        );
    }

    /// Recarga automática não é gesto do autor: o `Ctrl+Z` continua desfazendo a coluna
    /// que ele acrescentou, e não a recarga que chegou sozinha.
    #[test]
    fn a_recarga_auto_preserva_o_ultimo_gesto() {
        let mut app = painel_com_duas_fontes();
        app.project.fonte_mut("clientes").unwrap().ttl = Some(30);
        app.semear_estampas();
        app.add_coluna("clientes", "total", FieldType::Inteiro);
        assert!(app.data_undo.is_some(), "o gesto do autor tem desfazer");
        // A recarga devolve exatamente o que o projeto já tem: nada mudou do lado do
        // conector, e o que sobra para provar é o gesto que ficou no desfazer.
        app.semear_estampas();
        let igual = app.project.fonte("clientes").unwrap().clone();
        app.aplicar_busca(RetornoBusca {
            nome: "clientes".into(),
            origem: "csv:clientes.csv".into(),
            auto: true,
            resultado: Ok(igual),
        });
        app.desfazer_fontes();
        let campos = app.project.fonte("clientes").unwrap().campos.clone();
        let nomes: Vec<&str> = campos.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(
            nomes,
            vec!["id", "nome"],
            "o Ctrl+Z desfaz a coluna que o autor acrescentou, não a recarga"
        );
    }

    /// O aperto no botão passa por cima do CSV que é a origem, com escrita temporária +
    /// `rename`: se o `.aether-tmp` sobrar, uma queda no meio do caminho deixou arquivo
    /// sujo na pasta do autor.
    #[test]
    fn gravar_na_origem_escreve_o_csv_e_limpa_o_temporario() {
        let dir = std::env::temp_dir().join(format!("aether-ide-gravar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("clientes.csv");
        std::fs::write(&csv, "id,nome\n1,douglas\n").unwrap();
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_field("nome", FieldType::Texto)
            .with_origem("csv:clientes.csv");
        fonte.push_bruto(&["1", "douglas"]);
        fonte.push_bruto(&["2", "marina"]);
        let mut app = painel_com_duas_fontes();
        app.project_path = dir.join("loja.aetherproj").display().to_string();
        app.project.sources = vec![fonte];
        app.data_selected = Some("clientes".into());
        app.fonte_recusada.insert("clientes".into());

        app.gravar_na_origem("clientes");

        let depois = std::fs::read_to_string(&csv).unwrap();
        assert_eq!(
            depois, "id,nome\n1,douglas\n2,marina\n",
            "a grade inteira foi para o CSV da origem, por cima do que estava lá"
        );
        assert!(
            !dir.join("clientes.csv.aether-tmp").exists(),
            "o temporário não sobra na pasta do projeto"
        );
        assert!(
            app.fonte_recusada.is_empty(),
            "gravar na origem é o autor dizendo que a grade é a do conector"
        );
        assert_eq!(
            app.data_feed,
            Some((true, "2 linhas em clientes.csv".to_string())),
            "a mensagem diz quantas linhas foram e em qual caminho"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Gravar na origem é contrato do conector, não humor do IDE. Cada recusa tem nome
    /// próprio: trocar os braços faria o CSV ou o REST prometer o que a tabela reconcilia.
    #[test]
    fn gravar_recusa_o_que_nao_e_tabela_inteira() {
        let dir = std::env::temp_dir().join(format!("aether-ide-recusa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = painel_com_duas_fontes();
        app.project_path = dir.join("loja.aetherproj").display().to_string();

        for (origem, recusa) in [
            (
                "sqlite:loja.db#SELECT * FROM pedidos WHERE id > 1",
                "a origem «SELECT * FROM pedidos WHERE id > 1» é uma consulta — o Aether só \
                 grava em tabela inteira, como sqlite:loja.db#tabela",
            ),
            (
                "https://api.loja/x#data.itens",
                "a origem REST recebe a linha pelo botão \"mandar\", com a operação declarada em \
                 \"operação de escrita\" — esta grade não vira uma fila de POSTs",
            ),
            (
                "odbc:DSN_LOJA#SELECT * FROM clientes WHERE id > 1",
                "a origem «SELECT * FROM clientes WHERE id > 1» é uma consulta — o Aether só \
                 grava em tabela inteira, como odbc:DSN_LOJA#tabela",
            ),
            (
                "nota do autor",
                "a origem «nota do autor» não é um conector",
            ),
        ] {
            let mut fonte = DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem(origem);
            fonte.push_bruto(&["1"]);
            app.project.sources = vec![fonte];
            app.data_feed = None;

            app.gravar_na_origem("clientes");

            assert_eq!(
                app.data_feed,
                Some((false, recusa.to_string())),
                "a origem {origem} recusa a escrita com nome próprio"
            );
            assert!(
                app.confirm_gravar.is_none(),
                "recusa não abre confirmação: não há o que gravar"
            );
        }

        // Odbc de tabela inteira não é mais recusa do IDE: ele chega no conector e volta com
        // a recusa do gerenciador, que nomeia a conexão. Nada escreve aqui — o DSN não existe,
        // e a prova de que o braço está vivo é justamente falar com o gerenciador.
        #[cfg(windows)]
        {
            let mut fonte = DataSource::new("clientes")
                .with_field("id", FieldType::Inteiro)
                .with_origem("odbc:DSN_AETHER_QUE_NAO_EXISTE#clientes");
            fonte.push_bruto(&["1"]);
            app.project.sources = vec![fonte];
            app.data_feed = None;

            app.gravar_na_origem("clientes");

            let (_, aviso) = app.data_feed.clone().unwrap();
            assert!(
                aviso.contains("não conectei em «DSN_AETHER_QUE_NAO_EXISTE»"),
                "a escrita odbc alcança o gerenciador: {aviso}"
            );
            assert!(
                app.confirm_gravar.is_none(),
                "sem conexão aberta não há o que confirmar"
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Sem mudança nenhuma a escrita diz isso em vez de contar zero a zero, e não pede
    /// confirmação: não há o que apagar.
    #[test]
    fn gravar_na_tabela_que_ja_esta_igual_diz_que_nada_mudou() {
        let dir = std::env::temp_dir().join(format!("aether-ide-parado-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let banco = dir.join("loja.db");
        let conexao = rusqlite::Connection::open(&banco).unwrap();
        conexao
            .execute_batch(
                "CREATE TABLE clientes (id INTEGER PRIMARY KEY, nome TEXT);
                 INSERT INTO clientes VALUES (1,'douglas');",
            )
            .unwrap();
        drop(conexao);

        let origem = format!("sqlite:{}#clientes", banco.display());
        let mut app = painel_com_duas_fontes();
        app.project_path = dir.join("loja.aetherproj").display().to_string();
        app.project.sources = vec![aether_data::fonte("clientes", &origem, &dir).unwrap()];
        app.data_selected = Some("clientes".into());
        app.data_feed = None;

        app.gravar_na_origem("clientes");

        assert_eq!(
            app.data_feed,
            Some((true, "nada mudou em clientes".to_string())),
            "gravar sem mudança não conta zero a zero"
        );
        assert!(
            app.confirm_gravar.is_none(),
            "sem remoção a escrita sai direta, sem pedir confirmação"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Com remoção, o aperto não escreve na hora: o ensaio conta e o IDE pede
    /// confirmação, porque remover é a única parte que não volta. A confirmação grava.
    #[test]
    fn gravar_na_tabela_com_remocao_pede_confirmacao_e_grava() {
        let dir = std::env::temp_dir().join(format!("aether-ide-confirma-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let banco = dir.join("loja.db");
        let conexao = rusqlite::Connection::open(&banco).unwrap();
        conexao
            .execute_batch(
                "CREATE TABLE clientes (id INTEGER PRIMARY KEY, nome TEXT);
                 INSERT INTO clientes VALUES (1,'douglas'),(2,'marina');",
            )
            .unwrap();
        drop(conexao);

        let origem = format!("sqlite:{}#clientes", banco.display());
        let mut fonte = aether_data::fonte("clientes", &origem, &dir).unwrap();
        // A grade perdeu a linha da marina: gravar é dizer que ela saiu da tabela.
        fonte.linhas.remove(1);
        let mut app = painel_com_duas_fontes();
        app.project_path = dir.join("loja.aetherproj").display().to_string();
        app.project.sources = vec![fonte];
        app.data_selected = Some("clientes".into());
        app.data_feed = None;

        app.gravar_na_origem("clientes");

        assert!(
            app.confirm_gravar.is_some(),
            "a parte que apaga pede confirmação antes de acontecer"
        );
        assert_eq!(app.data_feed, None, "o ensaio não é mensagem de concluído");
        assert_eq!(
            aether_data::fonte("clientes", &origem, &dir)
                .unwrap()
                .linhas
                .len(),
            2,
            "antes da confirmação a tabela está intacta"
        );

        app.gravar_confirmada();

        assert!(app.confirm_gravar.is_none(), "a confirmação fecha o pedido");
        assert_eq!(
            app.data_feed,
            Some((true, "1 linha removida em clientes".to_string())),
            "a mensagem diz o que a escrita deixou na tabela"
        );
        assert_eq!(
            aether_data::fonte("clientes", &origem, &dir)
                .unwrap()
                .linhas
                .len(),
            1,
            "depois da confirmação a marina saiu da tabela"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// O cabeçalho do arquivo manda: reescrevê-lo calaria quem lê o CSV por fora do
    /// Aether. A recusa diz os dois conjuntos e não toca no arquivo.
    #[test]
    fn gravar_recusa_o_cabecalho_que_nao_e_da_fonte() {
        let dir = std::env::temp_dir().join(format!("aether-ide-cabeca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("clientes.csv");
        std::fs::write(&csv, "id,total\n1\n").unwrap();
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_field("nome", FieldType::Texto)
            .with_origem("csv:clientes.csv");
        fonte.push_bruto(&["1", "douglas"]);
        let mut app = painel_com_duas_fontes();
        app.project_path = dir.join("loja.aetherproj").display().to_string();
        app.project.sources = vec![fonte];
        app.data_selected = Some("clientes".into());

        app.gravar_na_origem("clientes");

        assert_eq!(
            app.data_feed,
            Some((
                false,
                "o cabeçalho de clientes.csv é «id,total» e a fonte tem «id,nome» — \
                 nada foi reescrito"
                    .to_string()
            )),
            "a recusa nomeia os dois cabeçalhos em conflito"
        );
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            "id,total\n1\n",
            "o arquivo do autor fica como estava"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Uma porta local que ninguém escuta: o aperto falha na hora, sem sair da máquina e
    /// sem bater em API de verdade — os testes do IDE não escrevem em servidor nenhum.
    fn porta_livre() -> u16 {
        let escala = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = escala.local_addr().unwrap().port();
        drop(escala);
        porta
    }

    /// A fonte REST que o painel desenha: endereço na máquina, uma linha (`id=7`, `nome=Ana`)
    /// e a operação declarada — vazia quando o autor ainda não declarou nada.
    fn painel_rest(origem: &str, escrita: &str) -> AetherIde {
        let mut fonte = DataSource::new("clientes")
            .with_field("id", FieldType::Inteiro)
            .with_field("nome", FieldType::Texto)
            .with_origem(origem);
        if !escrita.is_empty() {
            fonte = fonte.with_escrita(escrita);
        }
        fonte.push_bruto(&["7", "Ana"]);
        let mut app = AetherIde {
            project_path: "loja/loja.aetherproj".into(),
            doc: DesignDocument::new("TelaPrincipal"),
            project: AppProject {
                name: "loja".into(),
                sources: vec![fonte],
                ..AppProject::new("loja")
            },
            data_window: true,
            data_selected: Some("clientes".into()),
            data_rename: "clientes".into(),
            data_origem: origem.into(),
            data_origem_de: "clientes".into(),
            data_operacao: escrita.into(),
            data_operacao_de: "clientes".into(),
            ..Default::default()
        };
        app.editar_linha("clientes", 0);
        app
    }

    /// Declarar no painel é o gesto do autor: entra a forma canônica, o manifesto round-tripa
    /// com a chave, e nada de arquivo ou rede é tocado.
    #[test]
    fn a_operacao_declarada_fica_na_forma_canonica_do_manifesto() {
        let origem = format!("http://127.0.0.1:{}/pedidos", porta_livre());
        let mut app = painel_rest(&origem, "");

        app.ligar_operacao("clientes", &format!(" put {origem}/{{id}} "));

        let declarada = app
            .project
            .fonte("clientes")
            .unwrap()
            .escrita
            .clone()
            .unwrap();
        assert_eq!(
            declarada,
            format!("PUT {origem}/{{id}}"),
            "o verbo em caixa alta: put e PUT gravando diferente seria ruído no arquivo"
        );
        assert_eq!(
            app.data_operacao, declarada,
            "o campo passa a mostrar o que ficou declarado"
        );
        let manifesto = app.project.to_ron().unwrap();
        assert!(manifesto.contains("escrita:"), "{manifesto}");
        let volta = AppProject::from_ron(&manifesto).unwrap();
        assert_eq!(
            volta.fonte("clientes").unwrap().escrita.as_deref(),
            Some(declarada.as_str()),
            "o que o painel grava é o que o próximo abrir lê"
        );
        assert_eq!(
            app.data_feed.map(|ok| ok.0),
            Some(true),
            "declarar dá certo: a barra fica verde"
        );
        assert!(
            app.fontes_dirty,
            "a operação é mudança de projeto: pede Ctrl+S"
        );
    }

    /// Operação torta não entra no manifesto — e a recusa diz qual foi o passo errado, porque
    /// o autor precisa saber se é a origem, a coluna ou o endereço.
    #[test]
    fn a_operacao_torta_recusa_e_deixa_a_fonte_como_estava() {
        let porta = porta_livre();
        let origem = format!("http://127.0.0.1:{porta}/pedidos");
        let casos = [
            (
                format!("PUT {origem}/{{cliente}}"),
                "não tem essa coluna",
                "o {campo} tem que ser coluna da fonte",
            ),
            (
                "PUT api.acme.test/pedidos/{id}".into(),
                "não é um endereço",
                "sem esquema não há para onde mandar",
            ),
            (
                format!("DELETE http://127.0.0.1:{porta}/pedidos"),
                "não diz qual registro é",
                "DELETE sem {campo} não identifica a linha",
            ),
        ];
        for (texto, recusa, motivo) in casos {
            let mut app = painel_rest(&origem, "");
            app.data_feed = None;

            app.ligar_operacao("clientes", &texto);

            let (verde, mensagem) = app
                .data_feed
                .clone()
                .unwrap_or_else(|| panic!("{motivo} — {texto}"));
            assert!(!verde, "«{texto}» não pode ser aceito: {mensagem}");
            assert!(mensagem.contains(recusa), "{mensagem}");
            assert_eq!(
                app.project.fonte("clientes").unwrap().escrita,
                None,
                "a recusa não escreve manifesto: «{texto}»"
            );
        }
        // Origem que não é REST não tem onde escrever, por mais bem-escrita que seja a operação.
        let mut app = painel_rest("csv:clientes.csv", "");
        app.ligar_operacao("clientes", "PUT https://api.acme.test/pedidos/{id}");
        let (verde, mensagem) = app.data_feed.clone().unwrap();
        assert!(!verde, "csv não recebe operação: {mensagem}");
        assert!(mensagem.contains("não é REST"), "{mensagem}");
        assert_eq!(app.project.fonte("clientes").unwrap().escrita, None);
    }

    /// Tirar a operação é o volta-a-só-leitura, e o manifesto tem que ficar mudo: a chave
    /// `escrita` Some("") seria o mesmo projeto gravando duas formas diferentes.
    #[test]
    fn tirar_a_operacao_apaga_a_chave_do_manifesto() {
        let origem = format!("http://127.0.0.1:{}/pedidos", porta_livre());
        let mut app = painel_rest(&origem, &format!("PUT {origem}/{{id}}"));
        assert!(app.project.to_ron().unwrap().contains("escrita:"));

        app.ligar_operacao("clientes", "");

        assert_eq!(app.project.fonte("clientes").unwrap().escrita, None);
        assert!(
            !app.project.to_ron().unwrap().contains("escrita"),
            "fonte sem operação não escreve a chave"
        );
        assert_eq!(app.data_operacao, "");
        assert!(app.data_feed.clone().unwrap().1.contains("só de leitura"));
        assert!(
            app.escrita_pronta("clientes").is_none(),
            "sem operação não há botão de mandar"
        );
    }

    /// A prévia é o ensaio do aperto: monta o pedido com a linha dentro e o `%VAR%` como o
    /// autor escreveu — o valor do token nunca entra na tela do IDE.
    #[test]
    fn a_previa_do_painel_monta_o_pedido_sem_sair_do_lugar() {
        let segredo = "token-que-nao-pode-aparecer";
        unsafe { std::env::set_var("AETHER_TESTE_IDE_TOKEN", segredo) };
        unsafe { std::env::set_var("AETHER_TESTE_IDE_CANAL", "ide") };
        let origem = "http://127.0.0.1:9/pedidos{Authorization: Bearer %AETHER_TESTE_IDE_TOKEN%}"
            .to_string();
        let mut app = painel_rest(
            &origem,
            "PUT http://127.0.0.1:9/pedidos/{id}?canal=%AETHER_TESTE_IDE_CANAL%",
        );
        app.data_feed = None;

        app.preparar_escrita("clientes", 0);

        let escrita = app
            .confirm_escrita
            .clone()
            .expect("a prévia abre a confirmação");
        let previa = escrita.previa;
        assert_eq!(previa.verbo, "PUT");
        assert_eq!(
            previa.url, "http://127.0.0.1:9/pedidos/7?canal=%AETHER_TESTE_IDE_CANAL%",
            "a linha preenche o {{id}} e o %VAR% fica escrito como está no manifesto"
        );
        assert_eq!(
            previa.corpo.as_deref(),
            Some(r#"{"id":7,"nome":"Ana"}"#),
            "o corpo são as colunas da fonte com o tipo delas"
        );
        assert_eq!(previa.cabecalhos, vec!["Authorization".to_string()]);
        assert!(
            !previa.url.contains(segredo)
                && !previa.corpo.clone().unwrap_or_default().contains(segredo),
            "segredo não entra na prévia: {previa:?}"
        );
        assert_eq!(
            app.data_feed, None,
            "ensaiar não é mandar: a barra fica calada"
        );
    }

    /// Botão que não faz nada é linha de controle a mais: sem operação — ou com a origem
    /// escrita como nota — o aperto não tem para onde ir e diz isso.
    #[test]
    fn sem_operacao_declarada_nao_ha_o_que_mandar() {
        let origem = format!("http://127.0.0.1:{}/pedidos", porta_livre());
        let mut app = painel_rest(&origem, "");
        app.data_feed = None;

        app.preparar_escrita("clientes", 0);

        assert!(app.confirm_escrita.is_none());
        let (verde, mensagem) = app.data_feed.unwrap();
        assert!(
            !verde && mensagem.contains("declare a operação"),
            "{mensagem}"
        );

        let mut nota = painel_rest("nota do autor", "PUT http://127.0.0.1:9/pedidos/{id}");
        nota.data_feed = None;
        nota.preparar_escrita("clientes", 0);
        assert!(
            nota.confirm_escrita.is_none(),
            "nota de exibição não é REST"
        );
        assert!(!nota.data_feed.unwrap().0);

        // Linha que não existe mais também não abre confirmação: o índice veio da grade.
        let mut vivo = painel_rest(
            "http://127.0.0.1:9/pedidos",
            "PUT http://127.0.0.1:9/pedidos/{id}",
        );
        vivo.data_feed = None;
        vivo.preparar_escrita("clientes", 4);
        assert!(vivo.confirm_escrita.is_none());
        assert!(vivo.data_feed.unwrap().1.contains("não existe mais"));
    }

    /// O aperto no "Mandar" consome a confirmação e traz a recusa da rede em vermelho, com o
    /// endereço que o autor escreveu — nunca o ambiente dentro dele.
    #[test]
    fn o_aperto_num_servidor_que_nao_responde_vem_em_vermelho() {
        let porta = porta_livre();
        let origem = format!("http://127.0.0.1:{porta}/pedidos");
        let mut app = painel_rest(&origem, &format!("PUT {origem}/{{id}}"));

        app.preparar_escrita("clientes", 0);
        assert!(
            app.confirm_escrita.is_some(),
            "a prévia abriu a confirmação"
        );
        app.mandar_escrita();

        assert!(
            app.confirm_escrita.is_none(),
            "uma confirmação por aperto: o segundo clique não reenvia"
        );
        let (verde, mensagem) = app.data_feed.clone().unwrap();
        assert!(!verde, "sem servidor não há envio: {mensagem}");
        assert!(mensagem.contains("PUT"), "{mensagem}");
        assert!(
            mensagem.contains(&format!("{porta}")),
            "a recusa nomeia o endereço que o autor escreveu: {mensagem}"
        );
        assert!(
            !app.message.contains("PUT"),
            "a recusa de rede fica na linha vermelha do painel, não na barra: {}",
            app.message
        );
    }

    /// Um servidor de resposta única, na própria máquina: é o caminho verde do aperto provado
    /// sem escrever em API de verdade. A resposta sai depois do pedido inteiro — responder com
    /// ele pela metade é o que faz a conexão cair em vez de devolver o eco.
    fn servidor_de_mentira(corpo: &'static str) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let escala = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://127.0.0.1:{}/pedidos",
            escala.local_addr().unwrap().port()
        );
        let resposta = format!(
            "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\
             \r\nConnection: close\r\n\r\n{corpo}",
            corpo.len()
        );
        let servidor = std::thread::spawn(move || {
            let (mut cliente, _) = escala.accept().unwrap();
            let _ = cliente.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut bruto: Vec<u8> = Vec::new();
            let mut pedaço = [0u8; 1024];
            let mut cabeça = None;
            let mut prometido = 0usize;
            while bruto.len() < 16 * 1024 {
                match cliente.read(&mut pedaço) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        bruto.extend_from_slice(&pedaço[..n]);
                        if cabeça.is_none() {
                            cabeça = bruto.windows(4).position(|j| j == b"\r\n\r\n");
                            if let Some(fim) = cabeça {
                                prometido = String::from_utf8_lossy(&bruto[..fim])
                                    .to_lowercase()
                                    .split("content-length:")
                                    .nth(1)
                                    .and_then(|resto| {
                                        resto
                                            .trim_start()
                                            .split(|c: char| !c.is_ascii_digit())
                                            .next()
                                    })
                                    .and_then(|n| n.parse().ok())
                                    .unwrap_or(0);
                            }
                        }
                        if cabeça.is_some_and(|fim| bruto.len() - fim >= prometido) {
                            break;
                        }
                    }
                }
            }
            let _ = cliente.write_all(resposta.as_bytes());
            let _ = cliente.flush();
        });
        (url, servidor)
    }

    /// O aperto que dá certo conta o que a API respondeu nas duas linhas que o autor lê: a
    /// vermelha/verde do painel e a barra do IDE.
    #[test]
    fn o_aperto_verde_devolve_o_codigo_e_o_eco_da_api() {
        let (origem, servidor) = servidor_de_mentira(r#"{"id":7}"#);
        let mut app = painel_rest(&origem, &format!("PUT {origem}/{{id}}"));

        app.preparar_escrita("clientes", 0);
        assert!(
            app.confirm_escrita.is_some(),
            "a prévia abriu a confirmação"
        );
        app.mandar_escrita();
        servidor.join().unwrap();

        let (verde, mensagem) = app.data_feed.clone().unwrap();
        assert!(verde, "{mensagem}");
        assert!(mensagem.contains("PUT 201"), "{mensagem}");
        assert!(mensagem.contains(r#""id":7"#), "{mensagem}");
        assert!(app.message.starts_with("clientes: "), "{}", app.message);
        assert!(
            app.confirm_escrita.is_none(),
            "mandou: a confirmação se fechou"
        );
    }

    /// A linha é relida na hora do "Mandar": o texto digitado e ainda não gravado na grade não
    /// sai para a API, e é isso que a mensagem do aperto precisa refletir.
    #[test]
    fn o_aperto_manda_a_linha_gravada_e_nao_o_texto_em_edicao() {
        let porta = porta_livre();
        let origem = format!("http://127.0.0.1:{porta}/pedidos");
        let mut app = painel_rest(&origem, &format!("PUT {origem}/{{id}}"));
        app.data_edit_row = vec!["8".into(), "Digitado".into()];
        app.data_feed = None;

        app.preparar_escrita("clientes", 0);
        let previa = app.confirm_escrita.clone().unwrap().previa;

        assert_eq!(
            previa.corpo.as_deref(),
            Some(r#"{"id":7,"nome":"Ana"}"#),
            "o que sai é a linha do projeto, não o rascunho da célula"
        );
    }
}
