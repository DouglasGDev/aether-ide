//! Cursor vivo sobre uma fonte de dados — o papel do `TDataSource` no Delphi.
//!
//! O esquema e as linhas chegam do manifesto (via `aether_core::DataSource`, no
//! código gerado). Aqui mora o que interessa na tela: em qual linha estou, o que
//! está sendo editado sem postar ainda, e para onde o cursor vai.

use aether_core::{DataSource, DataValue, FieldType};

/// Uma fonte aberta: linhas + cursor + o que está em edição.
#[derive(Debug, Clone)]
pub struct Dataset {
    nome: String,
    campos: Vec<(String, FieldType)>,
    linhas: Vec<Vec<DataValue>>,
    /// As linhas como estavam antes da edição em aberto, indexadas junto.
    antes: Vec<Vec<DataValue>>,
    cursor: usize,
    editando: bool,
    pendente: bool,
    mudou: bool,
}

impl Dataset {
    /// Cria uma fonte vazia com o nome que a tela usa para buscá-la.
    pub fn novo(nome: &str) -> Self {
        Self {
            nome: nome.to_string(),
            campos: Vec::new(),
            linhas: Vec::new(),
            antes: Vec::new(),
            cursor: 0,
            editando: false,
            pendente: false,
            mudou: false,
        }
    }

    /// Abre a fonte declarada no projeto.
    pub fn desde(fonte: &DataSource) -> Self {
        let mut dataset = Self::novo(&fonte.nome);
        dataset.campos = fonte
            .campos
            .iter()
            .map(|c| (c.nome.clone(), c.tipo))
            .collect();
        dataset.linhas = fonte.linhas.clone();
        dataset.antes = dataset.linhas.clone();
        dataset
    }

    /// Declara uma coluna (usado pelo código gerado).
    pub fn coluna(mut self, nome: &str, tipo: FieldType) -> Self {
        self.campos.push((nome.to_string(), tipo));
        self
    }

    /// Adiciona uma linha já fechada (usado pelo código gerado).
    pub fn linha(mut self, valores: Vec<DataValue>) -> Self {
        self.linhas.push(valores.clone());
        self.antes.push(valores);
        self
    }

    pub fn nome(&self) -> &str {
        &self.nome
    }

    pub fn total(&self) -> usize {
        self.linhas.len()
    }

    pub fn esta_vazio(&self) -> bool {
        self.linhas.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Registro atual como número de página: "3/12" na barra da tela.
    pub fn posicao(&self) -> (usize, usize) {
        if self.linhas.is_empty() {
            (0, 0)
        } else {
            (self.cursor + 1, self.linhas.len())
        }
    }

    pub fn editando(&self) -> bool {
        self.editando
    }

    /// Alguém mexeu no cursor ou postou? O Runner usa para recolocar os valores na tela.
    pub fn mudou(&mut self) -> bool {
        let mudou = self.mudou;
        self.mudou = false;
        mudou
    }

    fn indice(&self, campo: &str) -> Option<usize> {
        self.campos.iter().position(|(n, _)| n == campo)
    }

    pub fn valor(&self, campo: &str) -> DataValue {
        let Some(coluna) = self.indice(campo) else {
            return DataValue::Vazio;
        };
        self.linhas
            .get(self.cursor)
            .and_then(|l| l.get(coluna))
            .cloned()
            .unwrap_or(DataValue::Vazio)
    }

    /// O texto do campo na linha atual — o que um Texto ou TextInput mostra.
    pub fn texto(&self, campo: &str) -> String {
        self.valor(campo).texto_exibicao()
    }

    pub fn numero(&self, campo: &str) -> Option<f64> {
        self.valor(campo).numero()
    }

    pub fn logico(&self, campo: &str) -> Option<bool> {
        self.valor(campo).booleano()
    }

    pub fn primeiro(&mut self) {
        self.mover(0);
    }

    pub fn ultimo(&mut self) {
        let ultimo = self.linhas.len().saturating_sub(1);
        self.mover(ultimo);
    }

    pub fn anterior(&mut self) {
        self.mover(self.cursor.saturating_sub(1));
    }

    /// Próxima linha; `false` quando já era a última — o botão desabilita sozinho.
    pub fn proximo(&mut self) -> bool {
        if self.cursor + 1 < self.linhas.len() {
            self.mover(self.cursor + 1);
            true
        } else {
            false
        }
    }

    /// Vai direto para uma linha; ignorado se ela não existe.
    pub fn ir_para(&mut self, indice: usize) {
        if indice < self.linhas.len() {
            self.mover(indice);
        }
    }

    /// O movimento que a declaração do desenho pede — é o que o `DBNavigator`
    /// faz quando o autor escolhe "próximo registro" sem escrever handler.
    pub fn mover_para(&mut self, op: aether_core::CursorOp) {
        match op {
            aether_core::CursorOp::Primeiro => self.primeiro(),
            aether_core::CursorOp::Anterior => self.anterior(),
            aether_core::CursorOp::Proximo => {
                self.proximo();
            }
            aether_core::CursorOp::Ultimo => self.ultimo(),
            aether_core::CursorOp::Acrescentar => self.acrescentar(),
            aether_core::CursorOp::Postar => self.postar(),
            aether_core::CursorOp::Reverter => self.reverter(),
        }
    }

    fn mover(&mut self, indice: usize) {
        if indice != self.cursor {
            self.cursor = indice;
            self.mudou = true;
        }
    }

    /// Abre a linha atual para edição, como `DataSource.Edit`.
    pub fn editar(&mut self) {
        if !self.esta_vazio() {
            self.editando = true;
        }
    }

    /// Escreve um valor na linha em edição (ou na atual, se ninguém chamou [`Dataset::editar`]).
    pub fn alterar(&mut self, campo: &str, valor: DataValue) {
        let Some(coluna) = self.indice(campo) else {
            return;
        };
        let Some(linha) = self.linhas.get_mut(self.cursor) else {
            return;
        };
        if linha.len() > coluna {
            linha[coluna] = valor;
            self.editando = true;
            self.mudou = true;
        }
    }

    /// Atalho para os campos de texto da tela.
    pub fn alterar_texto(&mut self, campo: &str, valor: &str) {
        let tipo = self.tipo(campo);
        self.alterar(
            campo,
            tipo.map_or(DataValue::texto(valor), |t| DataValue::analisar(t, valor)),
        );
    }

    pub fn alterar_numero(&mut self, campo: &str, valor: f64) {
        let tipo = self.tipo(campo);
        let valor = match tipo {
            Some(FieldType::Inteiro) => DataValue::Inteiro(valor.round() as i64),
            _ => DataValue::Decimal(valor),
        };
        self.alterar(campo, valor);
    }

    pub fn alterar_logico(&mut self, campo: &str, valor: bool) {
        self.alterar(campo, DataValue::Logico(valor));
    }

    fn tipo(&self, campo: &str) -> Option<FieldType> {
        self.indice(campo).map(|i| self.campos[i].1)
    }

    /// Grava a linha editada, como `DataSource.Post`: o valor passa a ser o registro.
    pub fn postar(&mut self) {
        if !self.editando {
            return;
        }
        if let Some(antes) = self.antes.get_mut(self.cursor)
            && let Some(linha) = self.linhas.get(self.cursor).cloned()
        {
            *antes = linha;
        }
        self.editando = false;
        self.pendente = false;
        self.mudou = true;
    }

    /// Desfaz o que não foi postado, como `DataSource.Cancel`. Numa linha nova, ela some.
    pub fn reverter(&mut self) {
        if !self.editando {
            return;
        }
        if self.pendente {
            self.linhas.remove(self.cursor);
            self.antes.remove(self.cursor);
            self.pendente = false;
            if self.cursor >= self.linhas.len() && self.cursor > 0 {
                self.cursor -= 1;
            }
        } else if let (Some(antes), Some(linha)) = (
            self.antes.get(self.cursor).cloned(),
            self.linhas.get_mut(self.cursor),
        ) {
            *linha = antes;
        }
        self.editando = false;
        self.mudou = true;
    }

    /// Linha nova em branco no fim, como `Append`: o usuário preenche e o handler posta.
    pub fn acrescentar(&mut self) {
        let vazio: Vec<DataValue> = self.campos.iter().map(|_| DataValue::Vazio).collect();
        self.linhas.push(vazio.clone());
        self.antes.push(vazio);
        self.cursor = self.linhas.len() - 1;
        self.editando = true;
        self.pendente = true;
        self.mudou = true;
    }

    /// Ordena as linhas por um campo, como o click no cabeçalho da grade.
    /// A linha atual é acompanhada pelo valor, não pelo índice.
    pub fn ordenar_por(&mut self, campo: &str, crescente: bool) {
        let Some(coluna) = self.indice(campo) else {
            return;
        };
        let atual = self
            .linhas
            .get(self.cursor)
            .and_then(|l| l.get(coluna))
            .cloned();
        let chave = |linha: &Vec<DataValue>| {
            linha
                .get(coluna)
                .cloned()
                .unwrap_or(DataValue::Vazio)
                .texto_exibicao()
                .to_lowercase()
        };
        let ordem = |a: &Vec<DataValue>, b: &Vec<DataValue>| match (a.get(coluna), b.get(coluna)) {
            // Coluna numérica ordena por número; o resto é ordem de texto.
            (Some(u), Some(v)) if u.numero().is_some() && v.numero().is_some() => u
                .numero()
                .unwrap()
                .partial_cmp(&v.numero().unwrap())
                .unwrap_or(std::cmp::Ordering::Equal),
            _ => chave(a).cmp(&chave(b)),
        };
        // O "antes" da edição acompanha a linha, senão reverter desfaz outra.
        let mut pares: Vec<(Vec<DataValue>, Vec<DataValue>)> = self
            .linhas
            .iter()
            .cloned()
            .zip(self.antes.iter().cloned())
            .collect();
        pares.sort_by(|a, b| ordem(&a.0, &b.0));
        if !crescente {
            pares.reverse();
        }
        self.linhas = pares.iter().map(|(l, _)| l.clone()).collect();
        self.antes = pares.iter().map(|(_, a)| a.clone()).collect();
        self.cursor = atual
            .and_then(|valor| {
                self.linhas
                    .iter()
                    .position(|l| l.get(coluna) == Some(&valor))
            })
            .unwrap_or(0);
        self.mudou = true;
    }

    /// Linhas prontas para uma grade: o texto de cada coluna, linha por linha.
    pub fn grade(&self, limite: usize) -> Vec<Vec<String>> {
        self.linhas
            .iter()
            .take(limite)
            .map(|l| l.iter().map(DataValue::texto_exibicao).collect())
            .collect()
    }

    pub fn colunas(&self) -> Vec<String> {
        self.campos.iter().map(|(n, _)| n.clone()).collect()
    }

    /// O texto de uma coluna inteira, registro por registro — é a lista que um
    /// `ListView` ligado mostra. Coluna que não existe devolve lista vazia.
    pub fn textos(&self, campo: &str) -> Vec<String> {
        let Some(posicao) = self.campos.iter().position(|(n, _)| n == campo) else {
            return Vec::new();
        };
        self.linhas
            .iter()
            .map(|l| {
                l.get(posicao)
                    .map(DataValue::texto_exibicao)
                    .unwrap_or_default()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonte() -> Dataset {
        Dataset::novo("pedido")
            .coluna("cliente", FieldType::Texto)
            .coluna("itens", FieldType::Inteiro)
            .coluna("pago", FieldType::Logico)
            .linha(vec![
                DataValue::texto("Ana"),
                DataValue::inteiro(2),
                DataValue::logico(true),
            ])
            .linha(vec![
                DataValue::texto("Bruno"),
                DataValue::inteiro(5),
                DataValue::logico(false),
            ])
            .linha(vec![
                DataValue::texto("Cíntia"),
                DataValue::inteiro(11),
                DataValue::logico(false),
            ])
    }

    #[test]
    fn o_cursor_para_nas_bordas() {
        let mut d = fonte();
        assert_eq!(d.posicao(), (1, 3));
        assert!(d.proximo());
        assert_eq!(d.texto("cliente"), "Bruno");
        assert!(d.proximo());
        assert!(!d.proximo(), "fim do arquivo não anda mais");
        assert_eq!(d.texto("cliente"), "Cíntia");
        d.primeiro();
        assert_eq!(d.texto("cliente"), "Ana");
        d.anterior();
        assert_eq!(d.cursor(), 0);
        d.ultimo();
        assert_eq!(d.texto("cliente"), "Cíntia");
        d.ir_para(99);
        assert_eq!(d.cursor(), 2, "linha que não existe não move o cursor");
    }

    #[test]
    fn sem_postar_a_edicao_reverte() {
        let mut d = fonte();
        d.editar();
        d.alterar_texto("cliente", "Ana Maria");
        assert_eq!(d.texto("cliente"), "Ana Maria");
        assert!(d.editando());
        d.reverter();
        assert_eq!(d.texto("cliente"), "Ana");
        assert!(!d.editando());
    }

    #[test]
    fn postar_grava_a_linha_e_o_valor_fica() {
        let mut d = fonte();
        d.ir_para(1);
        d.editar();
        d.alterar_numero("itens", 7.0);
        d.postar();
        assert_eq!(d.valor("itens"), DataValue::Inteiro(7));
        d.proximo();
        d.anterior();
        assert_eq!(d.numero("itens"), Some(7.0));
    }

    #[test]
    fn acrescentar_cria_linha_que_some_se_nao_postar() {
        let mut d = fonte();
        d.acrescentar();
        assert_eq!(d.total(), 4);
        assert_eq!(d.cursor(), 3);
        assert!(d.texto("cliente").is_empty());
        d.reverter();
        assert_eq!(d.total(), 3);
        assert_eq!(d.cursor(), 2);
    }

    #[test]
    fn ordenar_por_numero_e_por_texto() {
        let mut d = fonte();
        d.ordenar_por("itens", false);
        let ordem: Vec<String> = d.grade(3).iter().map(|l| l[0].clone()).collect();
        assert_eq!(ordem, vec!["Cíntia", "Bruno", "Ana"]);
        assert_eq!(d.texto("cliente"), "Ana", "o cursor acompanha o registro");
        d.ordenar_por("cliente", true);
        assert_eq!(d.posicao(), (1, 3));
    }

    #[test]
    fn o_painel_ve_as_linhas_como_texto() {
        let d = fonte();
        let grade = d.grade(2);
        assert_eq!(grade.len(), 2);
        assert_eq!(
            grade[0],
            vec!["Ana".to_string(), "2".into(), "verdadeiro".into()]
        );
        assert_eq!(d.colunas(), vec!["cliente", "itens", "pago"]);
    }

    #[test]
    fn campo_inexistente_e_vazio_em_vez_de_panicar() {
        let mut d = fonte();
        assert_eq!(d.valor("nada"), DataValue::Vazio);
        assert!(d.texto("nada").is_empty());
        d.alterar_texto("nada", "x");
        assert_eq!(d.total(), 3);
    }
}
