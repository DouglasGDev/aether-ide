//! O dedo: toque, arrasto de controle e rolagem. A mesma regra vale no celular e no
//! espelho, para o que se testa num se comportar igual no outro.

/// Quanto o dedo anda antes de o gesto virar rolagem em vez de toque.
pub const FOLGA: f32 = 10.0;

/// Um ponto fora de qualquer tela: soltar aqui não aperta nada.
pub const FORA: (f32, f32) = (-1000.0, -1000.0);

/// Quem recebe o gesto, em coordenadas lógicas da tela.
pub trait Tocavel {
    fn apertar(&mut self, ponto: (f32, f32));
    fn arrastar(&mut self, ponto: (f32, f32));
    fn soltar(&mut self, ponto: (f32, f32));
    /// Um controle deslizante está preso ao dedo: o movimento é dele, não da rolagem.
    fn arrastando_controle(&self) -> bool;
    /// `delta` positivo desce o conteúdo, como a roda do mouse.
    fn rolar(&mut self, ponto: (f32, f32), delta: f32);
}

struct Toque {
    inicio: (f32, f32),
    ultimo_y: f32,
    rolando: bool,
}

/// O gesto em andamento de um dedo.
#[derive(Default)]
pub struct Dedo {
    toque: Option<Toque>,
}

impl Dedo {
    pub fn baixo(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        self.toque = Some(Toque {
            inicio: ponto,
            ultimo_y: ponto.1,
            rolando: false,
        });
        alvo.apertar(ponto);
    }

    pub fn mover(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        let Some(toque) = self.toque.as_mut() else {
            return;
        };
        if alvo.arrastando_controle() {
            alvo.arrastar(ponto);
            return;
        }
        if !toque.rolando {
            if (ponto.1 - toque.inicio.1).abs() <= FOLGA {
                return;
            }
            toque.rolando = true;
            // Rolar não pode apertar o botão onde o gesto começou.
            alvo.soltar(FORA);
        }
        let delta = toque.ultimo_y - ponto.1;
        toque.ultimo_y = ponto.1;
        alvo.rolar(toque.inicio, delta);
    }

    pub fn cima(&mut self, alvo: &mut impl Tocavel, ponto: (f32, f32)) {
        if self.toque.take().is_some_and(|t| !t.rolando) {
            alvo.soltar(ponto);
        }
    }

    /// O sistema tomou o gesto (uma chamada, a barra de notificações): nada é apertado.
    pub fn cancelar(&mut self, alvo: &mut impl Tocavel) {
        self.cima(alvo, FORA);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Anotado {
        feito: Vec<String>,
        controle: bool,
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
        fn rolar(&mut self, _: (f32, f32), delta: f32) {
            self.feito.push(format!("rola {delta}"));
        }
    }

    #[test]
    fn tremer_pouco_ainda_e_toque() {
        let (mut dedo, mut alvo) = (Dedo::default(), Anotado::default());
        dedo.baixo(&mut alvo, (10.0, 100.0));
        dedo.mover(&mut alvo, (12.0, 100.0 + FOLGA));
        dedo.cima(&mut alvo, (12.0, 100.0 + FOLGA));
        assert_eq!(alvo.feito, ["aperta", "solta no ponto"]);
    }

    #[test]
    fn arrastar_rola_e_nao_aperta_o_que_estava_embaixo() {
        let (mut dedo, mut alvo) = (Dedo::default(), Anotado::default());
        dedo.baixo(&mut alvo, (10.0, 100.0));
        dedo.mover(&mut alvo, (10.0, 70.0));
        dedo.mover(&mut alvo, (10.0, 60.0));
        dedo.cima(&mut alvo, (10.0, 60.0));
        assert_eq!(alvo.feito, ["aperta", "solta fora", "rola 30", "rola 10"]);
    }

    #[test]
    fn o_controle_deslizante_fica_com_o_dedo_e_o_cancelamento_nao_aperta() {
        let (mut dedo, mut alvo) = (Dedo::default(), Anotado::default());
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
