//! QR code do tamanho de um endereço: modo byte, correção L, versões 1 a 5 (até 106 bytes,
//! um bloco só). Segue a ISO 18004.

/// (palavras de dados, palavras de correção) por versão, correção L.
const VERSOES: [(usize, usize); 5] = [(19, 7), (34, 10), (55, 15), (80, 20), (108, 26)];

/// A matriz do código, `true` = módulo escuro, sem a margem. `None` se não couber.
pub fn qr(dados: &[u8]) -> Option<Vec<Vec<bool>>> {
    // Quatro bits de modo e oito de contagem custam dois bytes.
    let versao = VERSOES.iter().position(|(n, _)| dados.len() + 2 <= *n)?;
    let (capacidade, correcao) = VERSOES[versao];
    let mut palavras = codificar(dados, capacidade);
    palavras.extend(resto(&palavras, &divisor(correcao)));

    let base = Grade::com_padroes(versao + 1);
    (0..8)
        .map(|mascara| {
            let mut grade = base.clone();
            grade.preencher(&palavras, mascara);
            grade.formato(mascara);
            grade
        })
        .min_by_key(Grade::penalidade)
        .map(|grade| grade.escuro)
}

fn codificar(dados: &[u8], capacidade: usize) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut por = |valor: u32, n: u32| bits.extend((0..n).rev().map(|i| valor >> i & 1 == 1));
    por(0b0100, 4);
    por(dados.len() as u32, 8);
    for b in dados {
        por(u32::from(*b), 8);
    }
    let terminador = (capacidade * 8 - bits.len()).min(4);
    bits.extend(std::iter::repeat_n(false, terminador));
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }
    let mut out: Vec<u8> = bits
        .chunks(8)
        .map(|c| c.iter().fold(0, |v, b| v << 1 | u8::from(*b)))
        .collect();
    out.extend(
        [236u8, 17]
            .iter()
            .cycle()
            .take(capacidade.saturating_sub(out.len())),
    );
    out
}

// ---------- Reed-Solomon em GF(256) ----------

fn vezes(a: u8, b: u8) -> u8 {
    let mut z: u16 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= u16::from(b >> i & 1) * u16::from(a);
    }
    z as u8
}

fn divisor(grau: usize) -> Vec<u8> {
    let mut out = vec![0u8; grau];
    out[grau - 1] = 1;
    let mut raiz = 1u8;
    for _ in 0..grau {
        for j in 0..grau {
            out[j] = vezes(out[j], raiz);
            if j + 1 < grau {
                out[j] ^= out[j + 1];
            }
        }
        raiz = vezes(raiz, 2);
    }
    out
}

fn resto(dados: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; divisor.len()];
    for b in dados {
        let fator = b ^ out.remove(0);
        out.push(0);
        for (casa, d) in out.iter_mut().zip(divisor) {
            *casa ^= vezes(*d, fator);
        }
    }
    out
}

// ---------- A grade ----------

#[derive(Clone)]
struct Grade {
    lado: usize,
    escuro: Vec<Vec<bool>>,
    /// Módulos dos padrões fixos, que não levam dados nem máscara.
    fixo: Vec<Vec<bool>>,
}

impl Grade {
    fn com_padroes(versao: usize) -> Self {
        let lado = 17 + 4 * versao;
        let mut g = Self {
            lado,
            escuro: vec![vec![false; lado]; lado],
            fixo: vec![vec![false; lado]; lado],
        };
        for i in 0..lado {
            g.fixar(6, i, i % 2 == 0);
            g.fixar(i, 6, i % 2 == 0);
        }
        // Os três localizadores, com a borda branca em volta.
        for (cx, cy) in [(3, 3), (lado - 4, 3), (3, lado - 4)] {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if (0..lado as i32).contains(&x) && (0..lado as i32).contains(&y) {
                        let d = dx.abs().max(dy.abs());
                        g.fixar(x as usize, y as usize, d != 2 && d != 4);
                    }
                }
            }
        }
        if versao > 1 {
            let p = lado - 7;
            for dy in 0..5 {
                for dx in 0..5 {
                    let anel = (dx as i32 - 2).abs().max((dy as i32 - 2).abs());
                    g.fixar(p + dx - 2, p + dy - 2, anel != 1);
                }
            }
        }
        // Reserva a área do formato; o valor vem depois da máscara.
        g.formato(0);
        g
    }

    fn fixar(&mut self, x: usize, y: usize, escuro: bool) {
        self.escuro[y][x] = escuro;
        self.fixo[y][x] = true;
    }

    fn formato(&mut self, mascara: u32) {
        // `01` é o nível L.
        let dado = 0b01 << 3 | mascara;
        let mut resto = dado;
        for _ in 0..10 {
            resto = (resto << 1) ^ ((resto >> 9) * 0x537);
        }
        let bits = (dado << 10 | resto) ^ 0x5412;
        let bit = |i: usize| bits >> i & 1 == 1;
        let lado = self.lado;
        for i in 0..6 {
            self.fixar(8, i, bit(i));
        }
        self.fixar(8, 7, bit(6));
        self.fixar(8, 8, bit(7));
        self.fixar(7, 8, bit(8));
        for i in 9..15 {
            self.fixar(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.fixar(lado - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.fixar(8, lado - 15 + i, bit(i));
        }
        self.fixar(8, lado - 8, true);
    }

    /// Escreve os bits em ziguezague, de duas colunas em duas, já com a máscara.
    fn preencher(&mut self, palavras: &[u8], mascara: u32) {
        let mut i = 0;
        let mut direita = self.lado - 1;
        while direita >= 1 {
            if direita == 6 {
                direita = 5;
            }
            for passo in 0..self.lado {
                for j in 0..2 {
                    let x = direita - j;
                    let sobe = (direita + 1) & 2 == 0;
                    let y = if sobe { self.lado - 1 - passo } else { passo };
                    if self.fixo[y][x] {
                        continue;
                    }
                    let dado = i < palavras.len() * 8 && palavras[i / 8] >> (7 - i % 8) & 1 == 1;
                    i += 1;
                    let soma = match mascara {
                        0 => (x + y) % 2,
                        1 => y % 2,
                        2 => x % 3,
                        3 => (x + y) % 3,
                        4 => (x / 3 + y / 2) % 2,
                        5 => x * y % 2 + x * y % 3,
                        6 => (x * y % 2 + x * y % 3) % 2,
                        _ => ((x + y) % 2 + x * y % 3) % 2,
                    };
                    let inverte = soma == 0;
                    self.escuro[y][x] = dado ^ inverte;
                }
            }
            if direita < 2 {
                break;
            }
            direita -= 2;
        }
    }

    /// Quanto menor, mais fácil de ler: faixas longas, blocos, falsos localizadores e
    /// desequilíbrio entre claro e escuro.
    fn penalidade(&self) -> usize {
        const FALSO: [u8; 11] = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0];
        let n = self.lado;
        let mut total = 0;
        for virado in [false, true] {
            for a in 0..n {
                let linha: Vec<u8> = (0..n)
                    .map(|b| {
                        let (x, y) = if virado { (a, b) } else { (b, a) };
                        u8::from(self.escuro[y][x])
                    })
                    .collect();
                for faixa in linha.chunk_by(|a, b| a == b) {
                    if faixa.len() >= 5 {
                        total += faixa.len() - 2;
                    }
                }
                for janela in linha.windows(11) {
                    if janela == FALSO || janela.iter().rev().eq(FALSO.iter()) {
                        total += 40;
                    }
                }
            }
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let c = self.escuro[y][x];
                if c == self.escuro[y][x + 1]
                    && c == self.escuro[y + 1][x]
                    && c == self.escuro[y + 1][x + 1]
                {
                    total += 3;
                }
            }
        }
        let escuros = self.escuro.iter().flatten().filter(|c| **c).count();
        total + (escuros * 20).abs_diff(n * n * 10) / (n * n) * 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_tamanho_segue_o_texto_e_os_localizadores_estao_nos_cantos() {
        for (bytes, lado) in [(10, 21), (30, 25), (50, 29), (70, 33), (106, 37)] {
            let grade = qr(&vec![b'a'; bytes]).expect("cabe");
            assert_eq!(grade.len(), lado, "{bytes} bytes");
            for (x, y) in [(0, 0), (lado - 7, 0), (0, lado - 7)] {
                assert!(grade[y][x] && grade[y + 3][x + 3] && !grade[y + 1][x + 1]);
            }
        }
        assert!(qr(&[0; 107]).is_none(), "grande demais");
    }

    /// Para conferir com um leitor de verdade: `QR_SAIDA=pasta cargo test -p
    /// aether-espelho` grava um PGM por tamanho.
    #[test]
    fn grava_amostras_quando_pedido() {
        let Ok(pasta) = std::env::var("QR_SAIDA") else {
            return;
        };
        for (i, texto) in [
            "http://10.0.0.2/",
            "http://192.168.0.7:47800/?k=01ab",
            "http://192.168.15.100:47800/?k=0123456789abcdef",
            "http://192.168.100.100:47800/?k=0123456789abcdef&mais=texto-comprido",
            "http://192.168.100.100:47800/?k=0123456789abcdef&mais=texto-comprido-ainda-maior-0123",
        ]
        .iter()
        .enumerate()
        {
            let grade = qr(texto.as_bytes()).expect("cabe");
            let lado = grade.len() + 8;
            let mut pgm = format!("P2 {0} {0} 255\n", lado * 8);
            for y in 0..lado * 8 {
                for x in 0..lado * 8 {
                    let (gx, gy) = (x / 8, y / 8);
                    let escuro = (4..lado - 4).contains(&gx)
                        && (4..lado - 4).contains(&gy)
                        && grade[gy - 4][gx - 4];
                    pgm.push_str(if escuro { "0 " } else { "255 " });
                }
                pgm.push('\n');
            }
            std::fs::write(format!("{pasta}/qr{i}.pgm"), pgm).unwrap();
            std::fs::write(format!("{pasta}/qr{i}.txt"), texto).unwrap();
        }
    }
}
