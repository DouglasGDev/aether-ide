//! «Meus componentes»: os *component templates* do Delphi. O autor monta um conjunto na
//! prancheta, guarda com um nome e passa a tê-lo na paleta de qualquer projeto — com os
//! eventos atribuídos e o código das funções que eles chamam.

use crate::*;
use aether_core::PropertyValue;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const EXTENSAO: &str = "aethercomp";
const MAX_NOME: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Modelo {
    pub(crate) nome: String,
    pub(crate) raiz: ComponentNode,
    /// Cada função chamada pelos eventos, com o comentário de cima — texto do `handlers.rs`.
    #[serde(default)]
    pub(crate) funcoes: Vec<Trecho>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Trecho {
    pub(crate) nome: String,
    pub(crate) codigo: String,
}

#[derive(Default)]
pub(crate) struct MeusComponentes {
    /// Pasta dos modelos quando não é a do usuário — é o que os testes usam.
    pub(crate) pasta: Option<PathBuf>,
    /// Lido do disco uma vez; guardar ou excluir manda reler.
    lista: Option<Vec<Modelo>>,
    /// Nome sendo digitado na janela «Guardar como componente».
    nomeando: Option<String>,
    excluir: Option<String>,
    aviso: String,
}

fn pasta_do_usuario() -> PathBuf {
    if let Some(pasta) = std::env::var_os("AETHER_COMPONENTES") {
        return PathBuf::from(pasta);
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Documents")
        .join("Aether")
        .join("componentes")
}

/// O nome vira nome de arquivo: sem barra, ponto ou o que mais tire o arquivo da pasta.
fn nome_de_modelo(bruto: &str) -> Result<String, String> {
    let nome = bruto.trim();
    let valido = !nome.is_empty()
        && nome.chars().count() <= MAX_NOME
        && nome
            .chars()
            .all(|c| c.is_alphanumeric() || " -_".contains(c));
    if valido {
        Ok(nome.to_string())
    } else {
        Err(format!(
            "Use um nome de até {MAX_NOME} letras, números, espaços, - ou _."
        ))
    }
}

fn cada_no<'a>(no: &'a ComponentNode, visita: &mut impl FnMut(&'a ComponentNode)) {
    visita(no);
    for filho in &no.children {
        cada_no(filho, visita);
    }
}

fn cada_no_mut(no: &mut ComponentNode, visita: &mut impl FnMut(&mut ComponentNode)) {
    visita(no);
    for filho in &mut no.children {
        cada_no_mut(filho, visita);
    }
}

fn eventos_de(tipo: &ComponentType) -> &'static [&'static str] {
    match tipo {
        ComponentType::Custom(nome) => aether_core::supported_events_for(nome),
        outro => aether_core::supported_events_for(&format!("{outro:?}")),
    }
}

/// A função com o comentário e os atributos de cima. A linha «chamado por» fica de fora: ela
/// descreve a tela de origem, não a que vai receber o componente.
fn trecho_de(fonte: &str, nome: &str) -> Option<String> {
    let funcao = aether_codegen::funcoes_do_arquivo(fonte)
        .into_iter()
        .find(|f| f.nome == nome && f.alcanca())?;
    let linhas: Vec<&str> = fonte.lines().collect();
    let mut inicio = funcao.linha.checked_sub(1)?;
    while inicio > 0 {
        let acima = linhas[inicio - 1].trim_start();
        if !(acima.starts_with("///") || acima.starts_with("#[")) {
            break;
        }
        inicio -= 1;
    }
    let corpo: Vec<&str> = linhas
        .get(inicio..funcao.fim.min(linhas.len()))?
        .iter()
        .copied()
        .filter(|linha| !linha.trim_start().starts_with("/// chamado por:"))
        .collect();
    Some(corpo.join("\n"))
}

/// Troca os nomes entre aspas — `app.text("Nome")` — pelos nomes das cópias. Passa por um
/// marcador para que `A → A2` não seja trocado de novo por `A2 → A3`.
fn trocar_nomes(codigo: &str, trocas: &[(String, String)]) -> String {
    let mut saida = codigo.to_string();
    for (casa, (de, _)) in trocas.iter().enumerate() {
        saida = saida.replace(&format!("\"{de}\""), &format!("\"\u{1}{casa}\u{1}\""));
    }
    for (casa, (_, para)) in trocas.iter().enumerate() {
        saida = saida.replace(&format!("\u{1}{casa}\u{1}"), para);
    }
    saida
}

fn livre(base: &str, usados: &HashSet<String>) -> String {
    if !usados.contains(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}{n}"))
        .find(|nome| !usados.contains(nome))
        .expect("há números de sobra")
}

/// Do componente até a raiz, ele mesmo primeiro.
fn linhagem(no: &ComponentNode, id: ComponentId) -> Option<Vec<&ComponentNode>> {
    if no.id == id {
        return Some(vec![no]);
    }
    no.children.iter().find_map(|filho| {
        linhagem(filho, id).map(|mut acima| {
            acima.push(no);
            acima
        })
    })
}

fn medida(dimensao: aether_core::Dimension, senao: f32) -> f32 {
    match dimensao {
        aether_core::Dimension::Px(px) => px,
        _ => senao,
    }
}

/// A peça cabe com folga. Sem isso, clicar no modelo com o original ainda selecionado
/// colaria a cópia dentro dele mesmo.
fn cabe(peca: &ComponentNode, em: &ComponentNode) -> bool {
    medida(peca.layout.width, 0.0) < medida(em.layout.width, f32::INFINITY)
        && medida(peca.layout.height, 0.0) < medida(em.layout.height, f32::INFINITY)
}

/// Quem recebe a peça: o selecionado se ele aceita e ela cabe, senão quem o contém, senão a
/// tela. Numa página de abas a peça vai para a aba que está na frente, como no arrastar e soltar.
fn destino<'a>(
    raiz: &'a ComponentNode,
    selecionado: Option<ComponentId>,
    peca: &ComponentNode,
) -> Option<&'a ComponentNode> {
    let tipo = &peca.component_type;
    let caminho = selecionado
        .and_then(|id| linhagem(raiz, id))
        .unwrap_or_else(|| vec![raiz]);
    for no in caminho {
        if no.component_type.accepts_children()
            && no.component_type.aceita_como_filho(tipo)
            && (no.id == raiz.id || cabe(peca, no))
        {
            return Some(no);
        }
        if no.component_type.is_page_control() && !tipo.is_tab_page() {
            let casa = match no.properties.get("selected") {
                Some(PropertyValue::Number(n)) => n.max(0.0) as usize,
                _ => 0,
            };
            if let Some(aba) = no.children.get(casa)
                && cabe(peca, aba)
            {
                return Some(aba);
            }
        }
    }
    None
}

fn altura(no: &ComponentNode) -> f32 {
    medida(no.layout.height, 40.0)
}

impl AetherIde {
    fn pasta_dos_modelos(&self) -> PathBuf {
        self.meus.pasta.clone().unwrap_or_else(pasta_do_usuario)
    }

    pub(crate) fn modelos(&mut self) -> Vec<Modelo> {
        if self.meus.lista.is_none() {
            let mut lista: Vec<Modelo> = std::fs::read_dir(self.pasta_dos_modelos())
                .into_iter()
                .flatten()
                .flatten()
                .map(|entrada| entrada.path())
                .filter(|caminho| caminho.extension().is_some_and(|e| e == EXTENSAO))
                .filter_map(|caminho| std::fs::read_to_string(caminho).ok())
                .filter_map(|texto| ron::from_str::<Modelo>(&texto).ok())
                .collect();
            lista.sort_by_key(|modelo| modelo.nome.to_lowercase());
            self.meus.lista = Some(lista);
        }
        self.meus.lista.clone().unwrap_or_default()
    }

    /// A peça selecionada, se é uma só e não é a própria tela.
    fn peca_para_guardar(&self) -> Option<&ComponentNode> {
        if self.selection.count() != 1 {
            return None;
        }
        let id = self.selection.primary()?;
        (id != self.doc.root.id)
            .then(|| self.doc.root.find(id))
            .flatten()
    }

    pub(crate) fn pedir_nome_do_modelo(&mut self) {
        self.flush_inspector();
        let Some(peca) = self.peca_para_guardar() else {
            self.message = "Selecione um componente (um só) para guardar na paleta.".into();
            return;
        };
        self.meus.nomeando = Some(peca.name.clone().unwrap_or_default());
        self.meus.aviso.clear();
    }

    /// Guarda a seleção com os eventos que rodam hoje — os atribuídos e os que o IDE liga pelo
    /// nome porque a função já está escrita — e o texto de cada uma.
    pub(crate) fn guardar_componente(&mut self, nome: &str) -> Result<(), String> {
        let nome = nome_de_modelo(nome)?;
        self.flush_inspector();
        let mut raiz = self
            .peca_para_guardar()
            .cloned()
            .ok_or("Selecione um componente para guardar.")?;
        self.load_handlers();
        let fonte = self.handlers_buffer.clone().unwrap_or_default();
        let escritas = aether_codegen::funcoes_escritas(&fonte);
        let doc = &self.doc;
        cada_no_mut(&mut raiz, &mut |no| {
            for evento in eventos_de(&no.component_type) {
                if no.events.iter().any(|b| b.event_name == *evento) {
                    continue;
                }
                if let Some(funcao) = aether_codegen::handler_for_event(doc, no.id, evento)
                    && escritas.contains(&funcao)
                {
                    no.events.push(aether_core::EventBinding::new(
                        no.id,
                        evento,
                        aether_core::EventHandler::CallFunction(funcao),
                    ));
                }
            }
        });
        let mut chamadas: Vec<String> = Vec::new();
        cada_no(&raiz, &mut |no| {
            for vinculo in &no.events {
                if let aether_core::EventHandler::CallFunction(funcao) = &vinculo.handler
                    && !chamadas.contains(funcao)
                {
                    chamadas.push(funcao.clone());
                }
            }
        });
        let funcoes = chamadas
            .iter()
            .filter_map(|funcao| {
                trecho_de(&fonte, funcao).map(|codigo| Trecho {
                    nome: funcao.clone(),
                    codigo,
                })
            })
            .collect();
        let modelo = Modelo {
            nome: nome.clone(),
            raiz,
            funcoes,
        };
        let pasta = self.pasta_dos_modelos();
        std::fs::create_dir_all(&pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
        let texto = ron::ser::to_string_pretty(&modelo, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        std::fs::write(pasta.join(format!("{nome}.{EXTENSAO}")), texto)
            .map_err(|e| e.to_string())?;
        self.meus.lista = None;
        self.message = format!("«{nome}» está em Meus componentes, na paleta.");
        Ok(())
    }

    /// Cola o modelo na tela. Nome já usado ganha número, e cada cópia leva a sua função: duas
    /// buscas de CEP na mesma tela não podem ler o campo uma da outra.
    pub(crate) fn inserir_componente(&mut self, modelo: &Modelo) -> Result<(), String> {
        self.flush_inspector();
        let mut peca = modelo.raiz.clone();
        peca.renew();
        let mut usados = self.used_names();
        let mut trocas: Vec<(String, String)> = Vec::new();
        cada_no_mut(&mut peca, &mut |no| {
            if let Some(antigo) = no.name.clone() {
                let novo = livre(&antigo, &usados);
                usados.insert(novo.clone());
                if novo != antigo {
                    trocas.push((antigo, novo.clone()));
                }
                no.name = Some(novo);
            }
        });
        let pai = destino(&self.doc.root, self.selection.primary(), &peca)
            .ok_or("Nada nesta tela aceita esse componente.")?;
        let pai_id = pai.id;
        let fundo = pai
            .children
            .iter()
            .map(|filho| filho.layout.y + altura(filho) + 8.0)
            .fold(8.0_f32, f32::max);
        let teto = if pai.id == self.doc.root.id {
            self.doc.metadata.target_height
        } else {
            altura(pai)
        };
        peca.layout.x = peca.layout.x.clamp(0.0, 16.0);
        peca.layout.y = fundo.min((teto - altura(&peca)).max(0.0));
        let casa = pai.children.len();

        self.load_handlers();
        let mut fonte = self.handlers_buffer.clone().unwrap_or_default();
        let mut declaradas: HashSet<String> = aether_codegen::funcoes_do_arquivo(&fonte)
            .into_iter()
            .map(|f| f.nome)
            .collect();
        let mut renomeadas: HashMap<String, String> = HashMap::new();
        let mut acrescentadas = 0;
        for trecho in &modelo.funcoes {
            let nome = livre(&trecho.nome, &declaradas);
            declaradas.insert(nome.clone());
            let codigo = trocar_nomes(&trecho.codigo, &trocas).replacen(
                &format!("fn {}(", trecho.nome),
                &format!("fn {nome}("),
                1,
            );
            if !fonte.is_empty() && !fonte.ends_with('\n') {
                fonte.push('\n');
            }
            fonte.push('\n');
            fonte.push_str(&codigo);
            fonte.push('\n');
            acrescentadas += 1;
            renomeadas.insert(trecho.nome.clone(), nome);
        }
        cada_no_mut(&mut peca, &mut |no| {
            for vinculo in &mut no.events {
                if let aether_core::EventHandler::CallFunction(funcao) = &mut vinculo.handler
                    && let Some(novo) = renomeadas.get(funcao)
                {
                    *funcao = novo.clone();
                }
            }
        });

        let id = peca.id;
        self.history.execute(
            Box::new(AddComponentCommand::new(Some(pai_id), peca, casa)),
            &mut self.doc,
        );
        if self.doc.root.find(id).is_none() {
            return Err("Não foi possível pôr o componente na tela.".into());
        }
        if acrescentadas > 0 {
            self.handlers_buffer = Some(fonte);
            self.handlers_dirty = true;
        }
        self.selection.select(id);
        self.message = format!("«{}» inserido — Ctrl+Z desfaz.", modelo.nome);
        Ok(())
    }

    pub(crate) fn excluir_componente(&mut self, nome: &str) -> Result<(), String> {
        let nome = nome_de_modelo(nome)?;
        std::fs::remove_file(self.pasta_dos_modelos().join(format!("{nome}.{EXTENSAO}")))
            .map_err(|e| e.to_string())?;
        self.meus.lista = None;
        Ok(())
    }

    /// A seção do alto da paleta: dobrada enquanto está vazia, para não empurrar a lista.
    pub(crate) fn draw_meus_componentes(&mut self, ui: &mut egui::Ui) {
        let modelos = self.modelos();
        let pode = self.peca_para_guardar().is_some();
        let titulo = format!("Meus componentes · {}", modelos.len());
        egui::CollapsingHeader::new(RichText::new(titulo).size(11.5).strong().color(MUTED))
            .id_salt("meus_componentes")
            .default_open(!modelos.is_empty())
            .show(ui, |ui| {
                for modelo in &modelos {
                    let detalhe = design::component_name(&modelo.raiz.component_type);
                    let linha = panel::item(ui, &modelo.nome, detalhe, false)
                        .on_hover_text("Clique para pôr uma cópia na tela · botão direito exclui");
                    if linha.clicked()
                        && let Err(erro) = self.inserir_componente(modelo)
                    {
                        self.message = erro;
                    }
                    linha.context_menu(|ui| {
                        if ui.button("Excluir…").clicked() {
                            self.meus.excluir = Some(modelo.nome.clone());
                            ui.close_menu();
                        }
                    });
                }
                if ui
                    .add_enabled(pode, egui::Button::new("Guardar seleção…"))
                    .on_hover_text(
                        "Monte um conjunto na tela, selecione o container dele e guarde: ele \
                         passa a aparecer aqui, com os eventos e o código.",
                    )
                    .on_disabled_hover_text("Selecione um componente na tela para guardar.")
                    .clicked()
                {
                    self.pedir_nome_do_modelo();
                }
            });
        ui.add_space(4.0);
    }

    pub(crate) fn show_componente_windows(&mut self, ctx: &egui::Context) {
        if let Some(mut nome) = self.meus.nomeando.take() {
            let mut continua = true;
            let mut guardar = false;
            egui::Window::new("Guardar como componente")
                .id(egui::Id::new("guardar_componente"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Nome que vai aparecer na paleta:");
                    let campo = ui.text_edit_singleline(&mut nome);
                    campo.request_focus();
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let desistiu = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if !self.meus.aviso.is_empty() {
                        ui.label(&self.meus.aviso);
                    }
                    ui.horizontal(|ui| {
                        guardar = ui.button("Guardar").clicked() || enter;
                        continua = !(ui.button("Cancelar").clicked() || desistiu);
                    });
                });
            if guardar {
                match self.guardar_componente(&nome) {
                    Ok(()) => continua = false,
                    Err(erro) => self.meus.aviso = erro,
                }
            }
            if continua {
                self.meus.nomeando = Some(nome);
            }
        }
        if let Some(nome) = self.meus.excluir.clone() {
            egui::Window::new("Excluir componente")
                .id(egui::Id::new("excluir_componente"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Excluir «{nome}» da paleta? As telas que já o usam não mudam."
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Excluir").clicked() {
                            if let Err(erro) = self.excluir_componente(&nome) {
                                self.message = erro;
                            }
                            self.meus.excluir = None;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.meus.excluir = None;
                        }
                    });
                });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn peca(tipo: ComponentType, nome: &str) -> ComponentNode {
        let mut no = aether_widgets::all_widget_defs()
            .into_iter()
            .find(|d| d.component_type == tipo)
            .unwrap()
            .create_node();
        no.name = Some(nome.into());
        no
    }

    fn nomes(no: &ComponentNode) -> Vec<String> {
        let mut out = Vec::new();
        cada_no(no, &mut |n| out.extend(n.name.clone()));
        out
    }

    #[test]
    fn nome_nao_sai_da_pasta() {
        assert_eq!(nome_de_modelo("  Busca de CEP ").unwrap(), "Busca de CEP");
        for ruim in ["", "../x", "a/b", "a\\b", "c.d", &"a".repeat(41)] {
            assert!(nome_de_modelo(ruim).is_err(), "{ruim:?} passou");
        }
    }

    #[test]
    fn a_troca_de_nomes_nao_troca_duas_vezes() {
        let trocas = vec![
            ("Campo".to_string(), "Campo2".to_string()),
            ("Campo2".to_string(), "Campo3".to_string()),
        ];
        assert_eq!(
            trocar_nomes("app.text(\"Campo\"); app.text(\"Campo2\");", &trocas),
            "app.text(\"Campo2\"); app.text(\"Campo3\");"
        );
    }

    /// Guardar leva o desenho e o código; cada cópia colada é independente da outra.
    #[test]
    fn cada_copia_leva_o_seu_codigo() {
        let pasta = std::env::temp_dir().join(format!("aether-comp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let mut app = AetherIde::default();
        app.meus.pasta = Some(pasta.join("modelos"));
        app.file_path = pasta.join("tela.aether").to_string_lossy().to_string();

        let mut caixa = peca(ComponentType::Container, "Busca");
        caixa.children.push(peca(ComponentType::TextInput, "Cep"));
        let mut botao = peca(ComponentType::Button, "Buscar");
        botao.events.push(aether_core::EventBinding::new(
            botao.id,
            "onClick",
            aether_core::EventHandler::CallFunction("buscar_on_click".into()),
        ));
        caixa.children.push(botao);
        let id = caixa.id;
        app.doc.root.children.push(caixa);
        app.selection.select(id);
        app.handlers_buffer = Some(
            "use aether_runtime::prelude::*;\n\n/// chamado por: Tela · Buscar [onClick]\n\
             /// Procura o CEP digitado.\npub fn buscar_on_click(app: &mut App) {\n    \
             let cep = app.text(\"Cep\").unwrap_or_default().to_string();\n    \
             app.message(&cep);\n}\n"
                .into(),
        );
        app.handlers_dirty = true;

        app.guardar_componente("Busca de CEP").unwrap();
        let modelo = app.modelos().pop().expect("o modelo foi para o disco");
        assert_eq!(modelo.funcoes.len(), 1);
        assert!(!modelo.funcoes[0].codigo.contains("chamado por"));
        assert!(modelo.funcoes[0].codigo.contains("/// Procura o CEP"));

        app.selection.deselect();
        app.inserir_componente(&modelo).unwrap();
        let copia = app.doc.root.children.last().unwrap();
        assert_eq!(nomes(copia), ["Busca2", "Cep2", "Buscar2"]);
        let fonte = app.handlers_buffer.clone().unwrap();
        assert!(
            fonte.contains("pub fn buscar_on_click2(app: &mut App)"),
            "{fonte}"
        );
        assert!(fonte.contains("app.text(\"Cep2\")"), "{fonte}");
        let botao = &copia.children[1];
        assert!(botao.events.iter().any(|b| matches!(
            &b.handler,
            aether_core::EventHandler::CallFunction(f) if f == "buscar_on_click2"
        )));
        app.doc.validate().unwrap();

        // Num projeto sem a função, ela entra com o nome que tinha.
        let mut outro = AetherIde::default();
        outro.meus.pasta = Some(pasta.join("modelos"));
        outro.file_path = pasta.join("outra.aether").to_string_lossy().to_string();
        outro.inserir_componente(&modelo).unwrap();
        let fonte = outro.handlers_buffer.clone().unwrap();
        assert!(
            fonte.contains("pub fn buscar_on_click(app: &mut App)"),
            "{fonte}"
        );
        assert_eq!(fonte.matches("fn buscar_on_click").count(), 1);

        // Com o original ainda selecionado a cópia vai para a tela, não para dentro dele.
        app.selection.select(id);
        app.inserir_componente(&modelo).unwrap();
        assert_eq!(app.doc.root.children.len(), 3);
        assert_eq!(app.doc.root.children[0].children.len(), 2);

        app.excluir_componente("Busca de CEP").unwrap();
        assert!(app.modelos().is_empty());
        let _ = std::fs::remove_dir_all(pasta);
    }
}
