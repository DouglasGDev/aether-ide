//! O projeto no disco: ler inteiro, mudar e gravar de um jeito que ninguém leia pela metade.

use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use aether_core::{AppProject, DesignDocument, Dimension};

/// O projeto aberto por uma chamada, com todas as telas já lidas.
pub(super) struct Aberto {
    pub(super) caminho: PathBuf,
    pub(super) projeto: AppProject,
    pub(super) telas: Vec<(String, DesignDocument)>,
    /// Cada arquivo e a versão dele, tirada antes de ler: uma gravação no meio da leitura
    /// aparece como mudança na próxima conferida.
    pub(super) versoes: Vec<(PathBuf, Versao)>,
}

pub(crate) type Versao = Option<(SystemTime, u64)>;

pub(crate) fn versao(caminho: &Path) -> Versao {
    let dados = std::fs::metadata(caminho).ok()?;
    Some((dados.modified().ok()?, dados.len()))
}

/// Escreve ao lado e troca de nome: quem estiver lendo vê o arquivo de antes ou o de
/// depois, nunca um pedaço.
pub(crate) fn gravar_inteiro(caminho: &Path, texto: &str) -> Result<(), String> {
    let nome = caminho
        .file_name()
        .ok_or("caminho sem nome de arquivo")?
        .to_string_lossy();
    let ao_lado = caminho.with_file_name(format!(".{nome}.{}.tmp", std::process::id()));
    std::fs::write(&ao_lado, texto)
        .and_then(|()| std::fs::rename(&ao_lado, caminho))
        .map_err(|erro| {
            let _ = std::fs::remove_file(&ao_lado);
            format!("{}: {erro}", caminho.display())
        })
}

/// O arquivo de uma tela mora na pasta do projeto. Um manifesto que aponte para fora não
/// pode fazer o agente ler nem gravar em outro lugar.
pub(super) fn arquivo_da_tela(pasta: &Path, arquivo: &str) -> Result<PathBuf, String> {
    let relativo = Path::new(arquivo);
    let dentro = !arquivo.is_empty()
        && relativo
            .components()
            .all(|parte| matches!(parte, Component::Normal(_)));
    if !dentro {
        return Err(format!(
            "a tela \"{arquivo}\" aponta para fora da pasta do projeto"
        ));
    }
    Ok(pasta.join(relativo))
}

/// `nome.aether`, ou `nome_2.aether` se já houver um arquivo com esse nome na pasta.
pub(crate) fn arquivo_livre(pasta: &Path, arquivo: &str) -> Result<String, String> {
    let base = arquivo.trim_end_matches(".aether");
    let mut candidato = arquivo.to_string();
    let mut n = 2;
    while arquivo_da_tela(pasta, &candidato)?.exists() {
        candidato = format!("{base}_{n}.aether");
        n += 1;
    }
    Ok(candidato)
}

pub(super) fn e_manifesto(caminho: &Path) -> bool {
    caminho
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("aetherproj"))
}

/// Uma tela nova, do tamanho que a IDE cria.
pub(super) fn tela_nova(nome: &str) -> DesignDocument {
    let mut doc = DesignDocument::new(nome);
    doc.root.layout.width = Dimension::Px(doc.metadata.target_width);
    doc.root.layout.height = Dimension::Px(doc.metadata.target_height);
    doc
}

impl Aberto {
    pub(super) fn ler(caminho: &Path) -> Result<Self, String> {
        if !e_manifesto(caminho) {
            return Err(format!(
                "{} não é um projeto: abra um arquivo .aetherproj",
                caminho.display()
            ));
        }
        let do_manifesto = versao(caminho);
        let texto = std::fs::read_to_string(caminho)
            .map_err(|erro| format!("{}: {erro}", caminho.display()))?;
        let projeto = AppProject::from_ron(&texto)
            .map_err(|erro| format!("projeto inválido ({}): {erro}", caminho.display()))?;
        let mut aberto = Self {
            caminho: caminho.to_path_buf(),
            projeto,
            telas: Vec::new(),
            versoes: vec![(caminho.to_path_buf(), do_manifesto)],
        };
        for tela in aberto.projeto.screens.clone() {
            let arquivo = arquivo_da_tela(aberto.pasta(), &tela.file)?;
            aberto.versoes.push((arquivo.clone(), versao(&arquivo)));
            // Tela que não abre é erro, nunca tela vazia: o vazio seria gravado por cima.
            let mut doc = crate::load_document(&arquivo)
                .map_err(|erro| format!("tela {} ({}): {erro}", tela.name, arquivo.display()))?;
            doc.name = tela.name.clone();
            aberto.telas.push((tela.name.clone(), doc));
        }
        Ok(aberto)
    }

    pub(super) fn pasta(&self) -> &Path {
        self.caminho
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }

    /// O nome exato, ou o único que só difere em maiúsculas.
    pub(super) fn nome_da_tela(&self, pedido: &str) -> Result<String, String> {
        let nomes = self.projeto.names();
        if nomes.contains(&pedido) {
            return Ok(pedido.to_string());
        }
        let baixo = pedido.to_lowercase();
        let mut parecidos = nomes.iter().filter(|nome| nome.to_lowercase() == baixo);
        match (parecidos.next(), parecidos.next()) {
            (Some(nome), None) => Ok(nome.to_string()),
            _ => Err(format!(
                "não existe a tela \"{pedido}\". Telas: {}",
                nomes.join(", ")
            )),
        }
    }

    pub(super) fn tela(&self, nome: &str) -> &DesignDocument {
        &self.telas[self.posicao(nome)].1
    }

    pub(super) fn tela_mut(&mut self, nome: &str) -> &mut DesignDocument {
        let posicao = self.posicao(nome);
        &mut self.telas[posicao].1
    }

    /// `ler` guarda uma tela por nome do manifesto, na mesma ordem.
    fn posicao(&self, nome: &str) -> usize {
        self.telas
            .iter()
            .position(|(tela, _)| tela == nome)
            .expect("a tela veio de nome_da_tela")
    }

    pub(super) fn gravar_tela(&self, nome: &str) -> Result<(), String> {
        let doc = self.tela(nome);
        doc.validate().map_err(|erro| erro.to_string())?;
        let texto = doc.to_ron().map_err(|erro| erro.to_string())?;
        let arquivo = self
            .projeto
            .file_of(nome)
            .ok_or_else(|| format!("a tela {nome} saiu do projeto"))?;
        gravar_inteiro(&arquivo_da_tela(self.pasta(), arquivo)?, &texto)
    }

    pub(super) fn gravar_manifesto(&self) -> Result<(), String> {
        self.projeto.validate().map_err(|erro| erro.to_string())?;
        let texto = self.projeto.to_ron().map_err(|erro| erro.to_string())?;
        gravar_inteiro(&self.caminho, &texto)
    }
}
