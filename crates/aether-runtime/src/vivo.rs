//! Fonte viva no app gerado: quando o prazo da fonte vence, a origem é lida de
//! novo numa thread e as linhas entram na tela sem travar a janela.
//!
//! O IDE já faz o mesmo no painel de Fontes de dados; aqui o prazo vale dentro do
//! app que o autor manda rodar. As regras são as de lá:
//!
//! * **Uma leitura por vez.** Disparar outra enquanto a anterior trabalha só
//!   engoliria o que o prazo já substituiu.
//! * **Erro não apaga nada.** As linhas boas ficam na tela, a tentativa marca o
//!   relógio, e uma origem fora do ar não vira leitura a cada tique.
//! * **Recusa é recusa.** Esquema que muda cala a fonte com o motivo na barra de
//!   status; registro em edição se cala só nesta volta e tenta de novo no prazo
//!   seguinte — ver [`Dataset::receber`].
//! * **`ttl: 0` é parada.** O manifesto guarda o número e o app não recarrega.
//!
//! O winit não tem timer e a janela parada não recebe evento nenhum: quem abre a
//! janela liga um [`Despertar`] (o proxy do laço de eventos) e o relógio de
//! [`vigiar`], que dorme até o próximo prazo — sem os dois a fonte viva só
//! recarregaria quando alguém mexesse no mouse.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::app::App;
use crate::data::{Dataset, Recusa};

/// Abre a origem declarada e devolve as linhas. Quem chama entrega a função que faz
/// isso — no app gerado é `data::recarregar`, que chama `aether-data`. O runtime não
/// depende de `aether-data`: qual conector abrir é decisão do projeto, não do runtime.
pub type Leitor = fn(&str, &str) -> Result<Dataset, String>;

/// Acorda o laço de eventos — o proxy do winit embrulhado numa closure, para este
/// módulo não depender da janela. Devolve `false` quando o laço já fechou.
pub type Despertar = Arc<dyn Fn() -> bool + Send + Sync + 'static>;

/// O relógio dorme isto quando nenhuma fonte tem prazo: a rede que nunca volta e a
/// fonte que se calou não podem deixar o relógio mudo para sempre.
pub const TICK_SEGURO: Duration = Duration::from_secs(5);

/// O que a thread da leitura devolve.
struct Retorno {
    resultado: Result<Dataset, String>,
}

/// Uma fonte com conector e prazo.
struct Plano {
    nome: String,
    origem: String,
    ttl: Duration,
    /// Quando a última leitura começou — a idade das linhas na tela. A tentativa
    /// marca o relógio: origem fora do ar não pode virar leitura a cada tique.
    lida_em: Instant,
    /// A leitura em andamento, se houver.
    em_voo: Option<Receiver<Retorno>>,
    /// A recarga que se calou, com o motivo — só o autor a religa.
    calada: Option<String>,
}

/// As fontes vivas do projeto, com o relógio de cada uma.
pub struct Vivas {
    planos: Vec<Plano>,
    leitor: Leitor,
    despertar: Option<Despertar>,
}

impl Vivas {
    /// As fontes que recarregam sozinhas: nome, origem para o app e o prazo em
    /// segundos do manifesto. `ttl: 0` (parada) fica de fora — o número continua
    /// gravado e o app não recarrega.
    pub fn novas(planos: Vec<(&str, &str, u32)>, leitor: Leitor) -> Self {
        Self {
            planos: planos
                .into_iter()
                .filter(|(_, _, ttl)| *ttl > 0)
                .map(|(nome, origem, ttl)| Plano {
                    nome: nome.to_string(),
                    origem: origem.to_string(),
                    ttl: Duration::from_secs(u64::from(ttl)),
                    lida_em: Instant::now(),
                    em_voo: None,
                    calada: None,
                })
                .collect(),
            leitor,
            despertar: None,
        }
    }

    /// O despertador do laço de eventos — quem abre a janela liga o proxy do winit
    /// aqui, para a linha que chegou poder pintar na hora em vez de esperar o prazo.
    pub fn acordar(mut self, despertar: Despertar) -> Self {
        self.despertar = Some(despertar);
        self
    }

    /// A fonte se calou nesta recarga? O motivo é o que a barra de status mostrou —
    /// é a resposta para «por que ela parou de recarregar».
    pub fn calada(&self, nome: &str) -> Option<&str> {
        self.planos
            .iter()
            .find(|plano| plano.nome == nome)
            .and_then(|plano| plano.calada.as_deref())
    }

    /// Dispara as leituras vencidas e devolve quantas saíram. Uma por vez por
    /// fonte: a fila só serviria para engolir o que o prazo já substituiu.
    pub fn regar(&mut self) -> usize {
        let mut disparadas = 0;
        for plano in &mut self.planos {
            if plano.em_voo.is_some() || plano.calada.is_some() {
                continue;
            }
            if plano.lida_em.elapsed() < plano.ttl {
                continue;
            }
            let (tx, rx) = mpsc::channel();
            let nome = plano.nome.clone();
            let origem = plano.origem.clone();
            let leitor = self.leitor;
            let despertar = self.despertar.clone();
            std::thread::spawn(move || {
                let resultado = leitor(&nome, &origem);
                // Se a janela fechou, o receptor morreu: o silêncio é o certo, não
                // um erro a reportar.
                let _ = tx.send(Retorno { resultado });
                if let Some(despertar) = despertar {
                    despertar();
                }
            });
            plano.em_voo = Some(rx);
            plano.lida_em = Instant::now();
            disparadas += 1;
        }
        disparadas
    }

    /// Colhe o que as threads devolveram e deposita nas fontes abertas. Devolve as
    /// frases para a barra de status — inclusive o motivo quando a recarga se cala.
    pub fn coletar(&mut self, app: &mut App) -> Vec<String> {
        let mut avisos: Vec<String> = Vec::new();
        for plano in &mut self.planos {
            let Some(rx) = plano.em_voo.take() else {
                continue;
            };
            let Ok(retorno) = rx.try_recv() else {
                // A thread ainda trabalha: o canal fica até o retorno chegar.
                plano.em_voo = Some(rx);
                continue;
            };
            plano.lida_em = Instant::now();
            match retorno.resultado {
                Err(erro) => avisos.push(format!(
                    "{}: a origem não abriu — {erro}. As linhas ficaram como estavam",
                    plano.nome
                )),
                Ok(dados) => match app.fonte_mut(&plano.nome) {
                    Some(dataset) => match dataset.receber(&dados) {
                        Ok(indice) => avisos.push(format!(
                            "{}: recarregado · {} linhas, no registro {}",
                            plano.nome,
                            dataset.total(),
                            indice + 1
                        )),
                        Err(Recusa::Esquema(motivo)) => {
                            // Esquema que muda nunca se conserta sozinho: a fonte se cala.
                            plano.calada = Some(motivo.clone());
                            avisos.push(format!("{}: {motivo}", plano.nome));
                        }
                        Err(Recusa::EmEdicao) => {
                            avisos.push(format!(
                                "{}: há um registro em edição — a recarga se cala e tenta de \
                                 novo no próximo prazo",
                                plano.nome
                            ));
                        }
                    },
                    None => {
                        plano.calada = Some("a fonte não está aberta no app".to_string());
                        avisos.push(format!("{}: a fonte não está aberta no app", plano.nome));
                    }
                },
            }
        }
        avisos
    }

    /// Quanto o relógio pode dormir sem mentir: o prazo que falta para a próxima
    /// leitura. Fonte em voo não conta — a thread acorda o laço quando devolve.
    pub fn proxima(&self) -> Option<Duration> {
        self.planos
            .iter()
            .filter(|plano| plano.em_voo.is_none() && plano.calada.is_none())
            .map(|plano| plano.ttl.saturating_sub(plano.lida_em.elapsed()))
            .min()
    }
}

/// O relógio das fontes vivas: dorme até o próximo prazo e acorda o laço de
/// eventos. É o que faz a fonte recarregar sozinha com a janela parada.
pub fn vigiar(vivas: Arc<Mutex<Vivas>>, despertar: Despertar) {
    std::thread::spawn(move || {
        loop {
            let durma = vivas.lock().map(|vivas| vivas.proxima()).ok().flatten();
            std::thread::sleep(durma.unwrap_or(TICK_SEGURO));
            // Laço fechado: o despertador recusa e o relógio pode dormir de vez.
            if !despertar() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::Widget;
    use aether_core::{DataValue, FieldType};

    /// O leitor de teste: lê do disco o caminho que veio em `origem`, como o
    /// `aether_data::fonte` faz. Assim o teste prova a thread e o canal de verdade.
    fn leitor_teste(nome: &str, origem: &str) -> Result<Dataset, String> {
        let caminho = origem.strip_prefix("csv:").unwrap_or(origem);
        let conteudo = std::fs::read_to_string(caminho)
            .map_err(|erro| format!("ler \"{caminho}\": {erro}"))?;
        let fonte =
            aether_core::DataSource::from_csv(nome, &conteudo).map_err(|erro| erro.to_string())?;
        Ok(Dataset::desde(&fonte))
    }

    /// O esquema que o CSV de teste traz: `id,cliente`.
    fn esquema() -> Dataset {
        Dataset::novo("pedidos")
            .coluna("id", FieldType::Inteiro)
            .coluna("cliente", FieldType::Texto)
    }

    fn app_com(fonte: Dataset) -> App {
        let mut state = std::collections::HashMap::new();
        crate::app::seed_state(&Widget::container("Painel"), &mut state);
        let mut app = App::new(state);
        app.datasets.insert(fonte.nome().to_string(), fonte);
        app
    }

    fn origem_de(dir: &std::path::Path, linhas: &str) -> String {
        let caminho = dir.join("pedidos.csv");
        std::fs::write(&caminho, format!("id,cliente\n{linhas}")).unwrap();
        format!("csv:{}", caminho.display())
    }

    /// Espera a thread entregar sem dormir um prazo inteiro: o canal só responde
    /// quando a leitura acabou.
    fn aguarde(vivas: &mut Vivas, app: &mut App) -> Vec<String> {
        for _ in 0..500 {
            let avisos = vivas.coletar(app);
            if !avisos.is_empty() || vivas.planos.iter().all(|plano| plano.em_voo.is_none()) {
                return avisos;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("a leitura não entregou em tempo");
    }

    /// Vence o prazo: a leitura sai da thread e as linhas entram na fonte aberta.
    #[test]
    fn o_prazo_vencido_recarrega_a_origem() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(esquema());
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 1)], leitor_teste);
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1, "o prazo venceu, a leitura saiu");
        assert_eq!(
            vivas.regar(),
            0,
            "uma por vez: a que está em voo não repete"
        );
        let avisos = aguarde(&mut vivas, &mut app);
        assert_eq!(avisos.len(), 1, "{}", avisos.join(" · "));
        assert!(avisos[0].contains("recarregado"), "{}", avisos[0]);
        assert_eq!(app.fonte("pedidos").unwrap().total(), 1);
        assert_eq!(app.fonte("pedidos").unwrap().texto("cliente"), "ana");
    }

    /// A leitura que voltou acorda o laço de eventos: sem isso a linha só pintaria no
    /// próximo prazo, com a janela parada esperando mouse.
    #[test]
    fn a_leitura_que_volta_acorda_o_laco() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(esquema());
        let acordados = Arc::new(Mutex::new(0usize));
        let conta = Arc::clone(&acordados);
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 1)], leitor_teste).acordar(
            Arc::new(move || {
                *conta.lock().unwrap() += 1;
                true
            }),
        );
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("recarregado"), "{}", avisos[0]);
        // O canal entrega antes de o despertador tocar: espera o toque, não assume.
        let mut acordou = false;
        for _ in 0..500 {
            acordou = *acordados.lock().unwrap() >= 1;
            if acordou {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            acordou,
            "a linha que chegou tem que acordar o laço para pintar na hora"
        );
    }

    /// O arquivo mudou no disco entre duas leituras: a tela acompanha.
    #[test]
    fn a_origem_que_mudou_no_disco_entra_na_tela() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(leitor_teste("pedidos", &origem).unwrap());
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 1)], leitor_teste);
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("recarregado"), "{}", avisos[0]);

        std::fs::write(
            dir.path().join("pedidos.csv"),
            "id,cliente\n1,ana\n2,bruno\n3,cintia\n",
        )
        .unwrap();
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("3 linhas"), "{}", avisos[0]);
        assert_eq!(app.fonte("pedidos").unwrap().total(), 3);
    }

    /// Origem fora do ar: nada é apagado, e a tentativa marca o relógio para o prazo
    /// voltar a vencer só depois do prazo inteiro.
    #[test]
    fn a_origem_que_nao_abre_deixa_as_linhas_como_estavam() {
        let dir = tempfile::tempdir().unwrap();
        let bom = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(leitor_teste("pedidos", &bom).unwrap());
        let sumiu = format!("csv:{}", dir.path().join("fora.csv").display());
        let mut vivas = Vivas::novas(vec![("pedidos", &sumiu, 60)], leitor_teste);
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(120);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].contains("não abriu"), "{}", avisos[0]);
        assert!(avisos[0].contains("como estavam"), "{}", avisos[0]);
        assert_eq!(app.fonte("pedidos").unwrap().total(), 1, "a reserva fica");
        assert_eq!(vivas.regar(), 0, "a tentativa marcou o relógio de 60 s");
        let faltam = vivas.proxima().unwrap();
        assert!(
            faltam > Duration::from_secs(59) && faltam <= Duration::from_secs(60),
            "o prazo inteiro volta a valer: {faltam:?}"
        );
    }

    /// Esquema que muda cala a fonte com o motivo; o próximo prazo nem dispara.
    #[test]
    fn a_recarga_de_esquema_diferente_cala_a_fonte() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(Dataset::novo("pedidos").coluna("outro", FieldType::Texto));
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 1)], leitor_teste);
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("colunas"), "{}", avisos[0]);
        assert!(vivas.calada("pedidos").is_some(), "a fonte se calou");
        assert_eq!(
            app.fonte("pedidos").unwrap().total(),
            0,
            "a tela não foi tocada"
        );
        assert_eq!(vivas.regar(), 0, "calada não recarrega");
        assert_eq!(
            vivas.proxima(),
            None,
            "sem fonte viva, o relógio não tem prazo"
        );
    }

    /// Registro em edição se cala só nesta volta: postado, o prazo seguinte recarrega.
    #[test]
    fn a_recarga_que_encontra_edicao_tenta_de_novo_no_prazo_seguinte() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut app = app_com(esquema().linha(vec![DataValue::Vazio, DataValue::texto("vazio")]));
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 1)], leitor_teste);
        app.fonte_mut("pedidos").unwrap().editar();
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("em edição"), "{}", avisos[0]);
        assert!(
            vivas.calada("pedidos").is_none(),
            "edição se cala uma volta só"
        );
        assert!(
            vivas.proxima().is_some(),
            "a fonte continua no relógio, só não disparou nesta volta"
        );

        // O aperto em postar passou: com a edição fechada o prazo seguinte recarrega.
        app.fonte_mut("pedidos").unwrap().postar();
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(2);
        assert_eq!(vivas.regar(), 1);
        let avisos = aguarde(&mut vivas, &mut app);
        assert!(avisos[0].contains("recarregado"), "{}", avisos[0]);
        assert_eq!(app.fonte("pedidos").unwrap().texto("cliente"), "ana");
    }

    /// `ttl: 0` é parada: o manifesto guarda o número e o app não recarrega.
    #[test]
    fn o_prazo_zero_deixa_a_fonte_fora_do_relogio() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut vivas = Vivas::novas(vec![("pedidos", &origem, 0)], leitor_teste);
        assert!(vivas.planos.is_empty());
        assert_eq!(vivas.proxima(), None);
        assert_eq!(vivas.regar(), 0);
    }

    /// O relógio dorme o prazo que falta, e fonte em voo não conta: a thread acorda
    /// o laço quando devolve.
    #[test]
    fn o_relogio_dorme_o_prazo_que_falta() {
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let mut vivas = Vivas::novas(vec![("a", &origem, 30), ("b", &origem, 5)], leitor_teste);
        vivas.planos[0].lida_em = Instant::now() - Duration::from_secs(10);
        let faltam = vivas.proxima().unwrap();
        assert!(
            faltam > Duration::from_secs(4) && faltam <= Duration::from_secs(5),
            "o prazo mais curto manda: {faltam:?}"
        );
        vivas.planos[1].lida_em = Instant::now();
        vivas.planos[1].em_voo = Some(mpsc::channel().1);
        let faltam = vivas.proxima().unwrap();
        assert!(
            faltam > Duration::from_secs(19) && faltam <= Duration::from_secs(20),
            "a fonte em voo sai da conta: {faltam:?}"
        );
    }

    /// O relógio dorme o prazo em vez de girar: com prazo de 1 s, 200 ms não acordam
    /// nada — e um segundo e meio acordam. É o que faz a fonte recarregar com a
    /// janela parada sem queimar um núcleo esperando.
    #[test]
    fn o_relogio_dorme_o_prazo_e_acorda_quando_vence() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let origem = origem_de(dir.path(), "1,ana\n");
        let vivas = Arc::new(Mutex::new(Vivas::novas(
            vec![("pedidos", &origem, 1)],
            leitor_teste,
        )));
        let toques = Arc::new(AtomicUsize::new(0));
        let conta = Arc::clone(&toques);
        vigiar(
            Arc::clone(&vivas),
            Arc::new(move || {
                conta.fetch_add(1, Ordering::SeqCst);
                true
            }),
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            toques.load(Ordering::SeqCst),
            0,
            "prazo de 1 s não vence em 200 ms: o relógio não pode girar em falso"
        );
        for _ in 0..200 {
            if toques.load(Ordering::SeqCst) >= 1 {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("com o prazo vencido o relógio tinha que acordar o laço");
    }
}
