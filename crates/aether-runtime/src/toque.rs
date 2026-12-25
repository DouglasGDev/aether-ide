//! O dedo: toque, toque longo, arrasto de controle, deslizar e rolagem. A mesma regra vale
//! no celular e no espelho, para o que se testa num se comportar igual no outro.

use std::time::{Duration, Instant};

/// Quanto o dedo anda antes de o gesto virar rolagem em vez de toque.
pub const FOLGA: f32 = 10.0;

/// Quanto o dedo precisa andar de lado, até soltar, para valer como deslizar.
pub const DESLIZE: f32 = 60.0;

/// Um ponto fora de qualquer tela: soltar aqui não aperta nada.
pub const FORA: (f32, f32) = (-1000.0, -1000.0);

/// Abaixo disto (px/s) o arrasto não arremessa a rolagem.
const ARREMESSO: f32 = 200.0;
/// Abaixo disto (px/s) a rolagem arremessada para.
const PARADA: f32 = 25.0;
/// Quanto a velocidade cai por segundo (exponencial).
const ATRITO: f32 = 3.5;
/// Dedo parado mais que isto antes de soltar não arremessa.
const PAUSA: Duration = Duration::from_millis(100);
const QUADRO: Duration = Duration::from_millis(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    Esquerda,
    Direita,
}

/// Quem recebe o gesto, em coordenadas lógicas da tela.
pub trait Tocavel {
    fn apertar(&mut self, ponto: (f32, f32));
    fn arrastar(&mut self, ponto: (f32, f32));
    fn soltar(&mut self, ponto: (f32, f32));
    /// Um controle deslizante está preso ao dedo: o movimento é dele, não da rolagem.
    fn arrastando_controle(&self) -> bool;
    /// `delta` positivo desce o conteúdo, como a roda do mouse. Devolve se algo andou.
    fn rolar(&mut self, ponto: (f32, f32), delta: f32) -> bool;
    /// O dedo ficou parado em cima. `true` quando o que está ali respondeu.
    fn toque_longo(&mut self) -> bool;
    /// O dedo deslizou de lado a partir de `inicio`.
    fn deslizar(&mut self, inicio: (f32, f32), lado: Lado);
}

#[derive(Clone, Copy, PartialEq)]
enum Gesto {
    Parado,
    Rolando,
    DeLado,
    /// O toque longo já respondeu: o resto do gesto não faz nada.
    Feito,
}

struct Toque {
    inicio: (f32, f32),
    ultimo_y: f32,
    gesto: Gesto,
    /// O componente debaixo do dedo está apertado.
    apertou: bool,
    desde: Instant,
    movido: Instant,
    velocidade: f32,
    esperou_longo: bool,
}

/// A rolagem que continua depois de o dedo sair.
struct Impulso {
    ponto: (f32, f32),
    velocidade: f32,
    ultimo: Instant,
}

/// O gesto em andamento de um dedo.
#[derive(Default)]
pub struct Dedo {
    toque: Option<Toque>,
    impulso: Option<Impulso>,
}

impl Dedo {
    pub fn baixo(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        self.baixo_em(alvo, ponto, Instant::now());
    }

    fn baixo_em(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32), agora: Instant) {
        // Tocar numa rolagem em movimento só a segura: nada é apertado.
        let freando = self.impulso.take().is_some();
        self.toque = Some(Toque {
            inicio: ponto,
            ultimo_y: ponto.1,
            gesto: Gesto::Parado,
            apertou: !freando,
            desde: agora,
            movido: agora,
            velocidade: 0.0,
            esperou_longo: false,
        });
        if !freando {
            alvo.apertar(ponto);
        }
    }

    pub fn mover(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        self.mover_em(alvo, ponto, Instant::now());
    }

    fn mover_em(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32), agora: Instant) {
        let Some(toque) = self.toque.as_mut() else {
            return;
        };
        if alvo.arrastando_controle() {
            alvo.arrastar(ponto);
            return;
        }
        if toque.gesto == Gesto::Parado {
            let lado = (ponto.0 - toque.inicio.0).abs();
            let altura = (ponto.1 - toque.inicio.1).abs();
            toque.gesto = if altura > FOLGA && altura >= lado {
                Gesto::Rolando
            } else if lado > 2.0 * FOLGA && lado > altura {
                Gesto::DeLado
            } else {
                return;
            };
            // Rolar ou deslizar não pode apertar o botão onde o gesto começou.
            if std::mem::take(&mut toque.apertou) {
                alvo.soltar(FORA);
            }
        }
        if toque.gesto == Gesto::Rolando {
            let delta = toque.ultimo_y - ponto.1;
            let tempo = agora.duration_since(toque.movido).as_secs_f32().max(0.004);
            let agora_vale = delta / tempo;
            toque.velocidade = if toque.velocidade == 0.0 {
                agora_vale
            } else {
                0.6 * agora_vale + 0.4 * toque.velocidade
            };
            toque.ultimo_y = ponto.1;
            toque.movido = agora;
            alvo.rolar(toque.inicio, delta);
        }
    }

    pub fn cima(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        self.cima_em(alvo, ponto, Instant::now());
    }

    fn cima_em(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32), agora: Instant) {
        // Um gesto rápido pode chegar sem nenhum movimento no meio.
        if self
            .toque
            .as_ref()
            .is_some_and(|toque| toque.gesto == Gesto::Parado)
        {
            self.mover_em(alvo, ponto, agora);
        }
        let Some(toque) = self.toque.take() else {
            return;
        };
        match toque.gesto {
            Gesto::Parado if toque.apertou => alvo.soltar(ponto),
            Gesto::DeLado => {
                let lado = ponto.0 - toque.inicio.0;
                let altura = (ponto.1 - toque.inicio.1).abs();
                if lado.abs() >= DESLIZE && lado.abs() > 2.0 * altura {
                    let para = if lado < 0.0 {
                        Lado::Esquerda
                    } else {
                        Lado::Direita
                    };
                    alvo.deslizar(toque.inicio, para);
                }
            }
            Gesto::Rolando
                if agora.duration_since(toque.movido) < PAUSA
                    && toque.velocidade.abs() >= ARREMESSO =>
            {
                self.impulso = Some(Impulso {
                    ponto: toque.inicio,
                    velocidade: toque.velocidade,
                    ultimo: agora,
                });
            }
            _ => {}
        }
    }

    /// O sistema tomou o gesto (uma chamada, a barra de notificações): nada é apertado.
    pub fn cancelar(&mut self, alvo: &mut impl Tocavel) {
        self.impulso = None;
        if self.toque.take().is_some_and(|toque| toque.apertou) {
            alvo.soltar(FORA);
        }
    }

    /// Interrompe a rolagem arremessada, como na troca de tela.
    pub fn parar(&mut self) {
        self.impulso = None;
    }

    /// O que depende de tempo: o toque longo e a rolagem arremessada. Devolve quando
    /// chamar de novo, ou `None` se não há nada pendente.
    pub fn tique(&mut self, alvo: &mut impl Tocavel, agora: Instant) -> Option<Instant> {
        if let Some(toque) = self.toque.as_mut()
            && toque.gesto == Gesto::Parado
            && toque.apertou
            && !toque.esperou_longo
        {
            let prazo = toque.desde + Duration::from_secs_f64(crate::interact::PRESSAO_LONGA);
            if agora < prazo {
                return Some(prazo);
            }
            toque.esperou_longo = true;
            if !alvo.arrastando_controle() && alvo.toque_longo() {
                toque.apertou = false;
                toque.gesto = Gesto::Feito;
            }
        }
        let impulso = self.impulso.as_mut()?;
        let passado = agora.saturating_duration_since(impulso.ultimo);
        // Um passo curto demais não muda a posição e pareceria o fim da lista.
        if passado < QUADRO {
            return Some(impulso.ultimo + QUADRO);
        }
        let tempo = passado.as_secs_f32().min(0.05);
        impulso.ultimo = agora;
        let andou = alvo.rolar(impulso.ponto, impulso.velocidade * tempo);
        impulso.velocidade *= (-ATRITO * tempo).exp();
        if !andou || impulso.velocidade.abs() < PARADA {
            self.impulso = None;
            return None;
        }
        Some(agora + QUADRO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Anotado {
        feito: Vec<String>,
        controle: bool,
        tem_longo: bool,
        /// Quanto ainda dá para rolar.
        resta: f32,
    }

    impl Tocavel for Anotado {
        fn apertar(&mut self, _: (f32, f32)) {
            self.feito.push("aperta".into());
        }
        fn arrastar(&mut self, ponto: (f32, f32)) {
            self.feito.push(format!("arrasta {}", ponto.0));
        }
        fn soltar(&mut self, ponto: (f32, f32)) {
            let onde = if ponto == FORA { "fora" } else { "no ponto" };
            self.feito.push(format!("solta {onde}"));
        }
        fn arrastando_controle(&self) -> bool {
            self.controle
        }
        fn rolar(&mut self, _: (f32, f32), delta: f32) -> bool {
            self.feito.push(format!("rola {delta:.0}"));
            let andou = self.resta > 0.0;
            self.resta -= delta.abs();
            andou
        }
        fn toque_longo(&mut self) -> bool {
            self.feito.push("longo".into());
            self.tem_longo
        }
        fn deslizar(&mut self, _: (f32, f32), lado: Lado) {
            self.feito.push(format!("desliza {lado:?}"));
        }
    }

    fn novo() -> (Dedo, Anotado) {
        let alvo = Anotado {
            resta: 10_000.0,
            ..Anotado::default()
        };
        (Dedo::default(), alvo)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn tremer_pouco_ainda_e_toque() {
        let (mut dedo, mut alvo) = novo();
        dedo.baixo(&mut alvo, (10.0, 100.0));
        dedo.mover(&mut alvo, (12.0, 100.0 + FOLGA));
        dedo.cima(&mut alvo, (12.0, 100.0 + FOLGA));
        assert_eq!(alvo.feito, ["aperta", "solta no ponto"]);
    }

    #[test]
    fn arrastar_rola_e_nao_aperta_o_que_estava_embaixo() {
        let (mut dedo, mut alvo) = novo();
        dedo.baixo(&mut alvo, (10.0, 100.0));
        dedo.mover(&mut alvo, (10.0, 70.0));
        dedo.mover(&mut alvo, (10.0, 60.0));
        assert_eq!(alvo.feito, ["aperta", "solta fora", "rola 30", "rola 10"]);
    }

    #[test]
    fn deslizar_de_lado_nao_aperta_e_diz_para_onde() {
        let (mut dedo, mut alvo) = novo();
        dedo.baixo(&mut alvo, (200.0, 100.0));
        dedo.mover(&mut alvo, (150.0, 104.0));
        dedo.cima(&mut alvo, (100.0, 106.0));
        assert_eq!(alvo.feito, ["aperta", "solta fora", "desliza Esquerda"]);

        // Sem movimento no meio, o soltar longe do começo também é deslizar.
        alvo.feito.clear();
        dedo.baixo(&mut alvo, (100.0, 100.0));
        dedo.cima(&mut alvo, (200.0, 100.0));
        assert_eq!(alvo.feito, ["aperta", "solta fora", "desliza Direita"]);

        // Curto demais para valer, mas já não era um toque.
        alvo.feito.clear();
        dedo.baixo(&mut alvo, (100.0, 100.0));
        dedo.mover(&mut alvo, (130.0, 100.0));
        dedo.cima(&mut alvo, (130.0, 100.0));
        assert_eq!(alvo.feito, ["aperta", "solta fora"]);
    }

    #[test]
    fn o_dedo_parado_dispara_o_toque_longo_e_soltar_depois_nao_clica() {
        let (mut dedo, mut alvo) = novo();
        alvo.tem_longo = true;
        let zero = Instant::now();
        dedo.baixo_em(&mut alvo, (10.0, 10.0), zero);
        assert_eq!(dedo.tique(&mut alvo, zero + ms(100)), Some(zero + ms(500)));
        assert_eq!(dedo.tique(&mut alvo, zero + ms(500)), None);
        dedo.mover_em(&mut alvo, (10.0, 90.0), zero + ms(600));
        dedo.cima_em(&mut alvo, (10.0, 90.0), zero + ms(700));
        assert_eq!(alvo.feito, ["aperta", "longo"]);

        // Sem quem responda, o dedo demorado continua sendo um toque.
        let (mut dedo, mut alvo) = novo();
        dedo.baixo_em(&mut alvo, (10.0, 10.0), zero);
        dedo.tique(&mut alvo, zero + ms(600));
        dedo.tique(&mut alvo, zero + ms(700));
        dedo.cima_em(&mut alvo, (10.0, 10.0), zero + ms(900));
        assert_eq!(alvo.feito, ["aperta", "longo", "solta no ponto"]);
    }

    #[test]
    fn o_arremesso_continua_perdendo_forca_e_o_toque_so_o_segura() {
        let (mut dedo, mut alvo) = novo();
        let zero = Instant::now();
        dedo.baixo_em(&mut alvo, (10.0, 300.0), zero);
        dedo.mover_em(&mut alvo, (10.0, 260.0), zero + ms(16));
        dedo.cima_em(&mut alvo, (10.0, 260.0), zero + ms(32));
        alvo.feito.clear();
        assert!(dedo.tique(&mut alvo, zero + ms(48)).is_some());
        assert!(dedo.tique(&mut alvo, zero + ms(64)).is_some());
        let passos: Vec<f32> = alvo
            .feito
            .iter()
            .map(|linha| linha[5..].parse().unwrap())
            .collect();
        assert!(passos[0] > passos[1] && passos[1] > 0.0, "{passos:?}");

        // Tocar segura a rolagem sem apertar o que está embaixo.
        alvo.feito.clear();
        dedo.baixo_em(&mut alvo, (10.0, 100.0), zero + ms(80));
        assert_eq!(dedo.tique(&mut alvo, zero + ms(96)), None);
        dedo.cima_em(&mut alvo, (10.0, 100.0), zero + ms(112));
        assert!(alvo.feito.is_empty(), "{:?}", alvo.feito);
    }

    #[test]
    fn o_arremesso_para_no_fim_da_lista_e_o_dedo_que_para_nao_arremessa() {
        let (mut dedo, mut alvo) = novo();
        let zero = Instant::now();
        alvo.resta = 40.0;
        dedo.baixo_em(&mut alvo, (10.0, 300.0), zero);
        dedo.mover_em(&mut alvo, (10.0, 260.0), zero + ms(16));
        dedo.cima_em(&mut alvo, (10.0, 260.0), zero + ms(32));
        assert_eq!(dedo.tique(&mut alvo, zero + ms(48)), None);

        let (mut dedo, mut alvo) = novo();
        dedo.baixo_em(&mut alvo, (10.0, 300.0), zero);
        dedo.mover_em(&mut alvo, (10.0, 260.0), zero + ms(16));
        dedo.cima_em(&mut alvo, (10.0, 260.0), zero + ms(400));
        assert_eq!(dedo.tique(&mut alvo, zero + ms(416)), None);
    }

    #[test]
    fn o_controle_deslizante_fica_com_o_dedo_e_o_cancelamento_nao_aperta() {
        let (mut dedo, mut alvo) = novo();
        alvo.controle = true;
        dedo.baixo(&mut alvo, (10.0, 100.0));
        dedo.mover(&mut alvo, (90.0, 160.0));
        dedo.cancelar(&mut alvo);
        assert_eq!(alvo.feito, ["aperta", "arrasta 90", "solta fora"]);
        // Sem gesto em andamento, mover e soltar não fazem nada.
        dedo.mover(&mut alvo, (0.0, 0.0));
        dedo.cima(&mut alvo, (0.0, 0.0));
        assert_eq!(alvo.feito.len(), 3);
    }
}
