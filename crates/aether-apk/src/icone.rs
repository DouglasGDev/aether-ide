//! O ícone do app no Android: o `icone.png` do projeto ou, sem ele, a inicial do nome
//! sobre a cor principal do tema.

use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontRef, point};
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

/// O nome que a montagem procura na pasta do projeto.
pub const ARQUIVO: &str = "icone.png";
/// Lado de uma camada do ícone adaptável: 108 dp na densidade mais alta.
const LADO: u32 = 432;
/// O que o aparelho mostra: os 72 dp do meio.
const VISIVEL: u32 = 288;
/// Um desenho de fundo transparente entra menor, para a máscara redonda não cortar.
const DESENHO: u32 = 200;
const ESCURO: [u8; 3] = [17, 24, 39];
const CLARO: [u8; 3] = [255, 255, 255];

/// As duas camadas que o Android compõe.
#[derive(Debug)]
pub struct Icone {
    frente: RgbaImage,
    fundo: [u8; 3],
}

/// O `icone.png` do projeto: na pasta do app gerado ou na pasta que o contém.
pub fn procurar(pasta_do_app: &Path) -> Option<PathBuf> {
    [Some(pasta_do_app), pasta_do_app.parent()]
        .into_iter()
        .flatten()
        .map(|pasta| pasta.join(ARQUIVO))
        .find(|caminho| caminho.is_file())
}

impl Icone {
    pub fn do_arquivo(caminho: &Path) -> Result<Self, String> {
        let erro = |motivo: String| {
            format!(
                "Não consegui usar {} como ícone: {motivo}",
                caminho.display()
            )
        };
        let imagem = image::ImageReader::open(caminho)
            .and_then(|leitor| leitor.with_guessed_format())
            .map_err(|e| erro(e.to_string()))?
            .decode()
            .map_err(|_| erro("não é uma imagem PNG válida".into()))?
            .to_rgba8();
        Self::da_imagem(&imagem).ok_or_else(|| erro("a imagem é toda transparente".into()))
    }

    fn da_imagem(imagem: &RgbaImage) -> Option<Self> {
        let (largura, altura) = imagem.dimensions();
        let cantos = [
            (0, 0),
            (largura - 1, 0),
            (0, altura - 1),
            (largura - 1, altura - 1),
        ]
        .map(|(x, y)| *imagem.get_pixel(x, y));
        if cantos.iter().all(|c| c[3] >= 250) {
            // Arte que preenche o quadrado ocupa a parte visível; o resto da camada
            // leva a cor dos cantos.
            let lado = largura.min(altura);
            let recorte = imageops::crop_imm(
                imagem,
                (largura - lado) / 2,
                (altura - lado) / 2,
                lado,
                lado,
            )
            .to_image();
            let fundo = std::array::from_fn(|i| {
                (cantos.iter().map(|c| u32::from(c[i])).sum::<u32>() / 4) as u8
            });
            return Some(Self {
                frente: no_meio(&redimensionar(&recorte, VISIVEL, VISIVEL)),
                fundo,
            });
        }
        let (x, y, l, a) = contorno(imagem)?;
        let recorte = imageops::crop_imm(imagem, x, y, l, a).to_image();
        let escala = DESENHO as f32 / l.max(a) as f32;
        let medida = |v: u32| ((v as f32 * escala).round() as u32).clamp(1, DESENHO);
        let arte = redimensionar(&recorte, medida(l), medida(a));
        let fundo = fundo_para(&arte);
        Some(Self {
            frente: no_meio(&arte),
            fundo,
        })
    }

    /// A primeira letra do nome, branca ou escura conforme a cor.
    pub fn da_inicial(rotulo: &str, cor: [u8; 3]) -> Self {
        let inicial = rotulo
            .chars()
            .find(|c| c.is_alphanumeric())
            .and_then(|c| c.to_uppercase().next())
            .unwrap_or('A');
        let tinta = if luminancia(cor) > 0.6 { ESCURO } else { CLARO };
        Self {
            frente: letra(inicial, tinta),
            fundo: cor,
        }
    }

    /// Como o aparelho mostra: o meio das camadas, com os cantos arredondados.
    pub fn previa(&self, lado: u32) -> RgbaImage {
        let [r, g, b] = self.fundo;
        let mut cheio = RgbaImage::from_pixel(LADO, LADO, Rgba([r, g, b, 255]));
        imageops::overlay(&mut cheio, &self.frente, 0, 0);
        let margem = (LADO - VISIVEL) / 2;
        let meio = imageops::crop_imm(&cheio, margem, margem, VISIVEL, VISIVEL).to_image();
        let mut pequeno = imageops::resize(&meio, lado, lado, FilterType::Lanczos3);
        let raio = lado as f32 * 0.24;
        let longe = |v: u32| {
            let v = v as f32 + 0.5;
            (raio - v).max(v - (lado as f32 - raio)).max(0.0)
        };
        for (x, y, pixel) in pequeno.enumerate_pixels_mut() {
            let fora = longe(x).hypot(longe(y)) - raio;
            pixel[3] = ((0.5 - fora).clamp(0.0, 1.0) * 255.0) as u8;
        }
        pequeno
    }

    /// Os recursos que o `aapt2` compila.
    pub(crate) fn escrever(&self, res: &Path) -> Result<(), String> {
        let criar = |nome: &str| {
            let pasta = res.join(nome);
            std::fs::create_dir_all(&pasta)
                .map(|()| pasta)
                .map_err(|e| e.to_string())
        };
        self.frente
            .save(criar("drawable-nodpi")?.join("icone_frente.png"))
            .map_err(|e| e.to_string())?;
        let [r, g, b] = self.fundo;
        std::fs::write(
            criar("values")?.join("icone.xml"),
            format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n  \
                 <color name=\"icone_fundo\">#{r:02x}{g:02x}{b:02x}</color>\n</resources>\n"
            ),
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            criar("mipmap-anydpi-v26")?.join("icone.xml"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">\n  \
             <background android:drawable=\"@color/icone_fundo\" />\n  \
             <foreground android:drawable=\"@drawable/icone_frente\" />\n\
             </adaptive-icon>\n",
        )
        .map_err(|e| e.to_string())
    }
}

fn luminancia([r, g, b]: [u8; 3]) -> f32 {
    (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0
}

/// Desenho claro sumiria no branco.
fn fundo_para(arte: &RgbaImage) -> [u8; 3] {
    let (soma, quantos) = arte
        .pixels()
        .filter(|p| p[3] > 128)
        .fold((0.0, 0u32), |(soma, n), p| {
            (soma + luminancia([p[0], p[1], p[2]]), n + 1)
        });
    if soma > 0.75 * quantos as f32 {
        ESCURO
    } else {
        CLARO
    }
}

/// O retângulo que tem alguma coisa visível: `(x, y, largura, altura)`.
fn contorno(imagem: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let visiveis = imagem
        .enumerate_pixels()
        .filter(|(_, _, p)| p[3] > 8)
        .map(|(x, y, _)| (x, y));
    let (x0, y0, x1, y1) = visiveis.fold(None, |caixa, (x, y)| {
        let (x0, y0, x1, y1) = caixa.unwrap_or((x, y, x, y));
        Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)))
    })?;
    Some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// Sem pré-multiplicar, a cor invisível dos pixels transparentes vaza para a borda.
fn redimensionar(imagem: &RgbaImage, largura: u32, altura: u32) -> RgbaImage {
    let mut entrada = imagem.clone();
    for pixel in entrada.pixels_mut() {
        let alfa = u32::from(pixel[3]);
        for canal in 0..3 {
            pixel[canal] = (u32::from(pixel[canal]) * alfa / 255) as u8;
        }
    }
    let mut saida = imageops::resize(&entrada, largura, altura, FilterType::Lanczos3);
    for pixel in saida.pixels_mut() {
        let alfa = u32::from(pixel[3]);
        for canal in 0..3 {
            // Pixel todo transparente não tem cor a recuperar.
            if let Some(cor) = (u32::from(pixel[canal]) * 255).checked_div(alfa) {
                pixel[canal] = cor.min(255) as u8;
            }
        }
    }
    saida
}

fn no_meio(arte: &RgbaImage) -> RgbaImage {
    let mut camada = RgbaImage::new(LADO, LADO);
    imageops::replace(
        &mut camada,
        arte,
        i64::from((LADO - arte.width()) / 2),
        i64::from((LADO - arte.height()) / 2),
    );
    camada
}

fn letra(c: char, tinta: [u8; 3]) -> RgbaImage {
    /// Quanto o traço engorda: a fonte que já vem no binário é fina.
    const REFORCO: i32 = 5;
    const ENSAIO: f32 = 200.0;
    let fonte = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT)
        .expect("a fonte vai dentro do binário");
    let mut id = fonte.glyph_id(c);
    if id.0 == 0 {
        id = fonte.glyph_id('A');
    }
    let contornar =
        |escala: f32| fonte.outline_glyph(id.with_scale_and_position(escala, point(0.0, 0.0)));
    let mut camada = RgbaImage::new(LADO, LADO);
    let Some(ensaio) = contornar(ENSAIO) else {
        return camada;
    };
    // A letra ocupa sempre a mesma altura, qualquer que seja.
    let caixa = ensaio.px_bounds();
    let escala = ENSAIO * (144.0 / caixa.height()).min(180.0 / caixa.width());
    let Some(desenho) = contornar(escala) else {
        return camada;
    };
    let caixa = desenho.px_bounds();
    let lado = LADO as i32;
    let x0 = (lado - caixa.width() as i32) / 2;
    let y0 = (lado - caixa.height() as i32) / 2;
    let mut mascara = vec![0.0f32; (LADO * LADO) as usize];
    desenho.draw(|x, y, cobertura| {
        let (x, y) = (x0 + x as i32, y0 + y as i32);
        if (0..lado).contains(&x) && (0..lado).contains(&y) {
            mascara[(y * lado + x) as usize] = cobertura.min(1.0);
        }
    });
    let largura = caixa.width() as i32 + REFORCO;
    let altura = caixa.height() as i32 + REFORCO;
    for y in (y0 - REFORCO).max(0)..(y0 + altura).min(lado) {
        for x in (x0 - REFORCO).max(0)..(x0 + largura).min(lado) {
            let mut maior = 0.0f32;
            for dy in -REFORCO..=REFORCO {
                for dx in -REFORCO..=REFORCO {
                    let (vx, vy) = (x + dx, y + dy);
                    if dx * dx + dy * dy <= REFORCO * REFORCO
                        && (0..lado).contains(&vx)
                        && (0..lado).contains(&vy)
                    {
                        maior = maior.max(mascara[(vy * lado + vx) as usize]);
                    }
                }
            }
            let [r, g, b] = tinta;
            camada.put_pixel(x as u32, y as u32, Rgba([r, g, b, (maior * 255.0) as u8]));
        }
    }
    camada
}

#[cfg(test)]
mod tests {
    use super::*;

    const AZUL: [u8; 3] = [37, 99, 235];

    fn visiveis(camada: &RgbaImage) -> (u32, u32, u32, u32) {
        contorno(camada).expect("tem desenho")
    }

    #[test]
    fn sem_imagem_o_icone_e_a_inicial_no_meio_da_cor_do_tema() {
        let icone = Icone::da_inicial("minha loja", AZUL);
        assert_eq!(icone.fundo, AZUL);
        assert_eq!(icone.frente.dimensions(), (LADO, LADO));
        let (x, y, l, a) = visiveis(&icone.frente);
        // Dentro da área que nenhuma máscara corta, e centrada.
        assert!(l <= 200 && a <= 170, "{l}x{a}");
        assert!((x + l / 2).abs_diff(LADO / 2) <= 2);
        assert!((y + a / 2).abs_diff(LADO / 2) <= 2);
        assert!(icone.frente.pixels().any(|p| p.0 == [255, 255, 255, 255]));
        let claro = Icone::da_inicial("x", [250, 250, 250]);
        assert!(claro.frente.pixels().any(|p| p.0 == [17, 24, 39, 255]));
    }

    #[test]
    fn nomes_diferentes_dao_letras_diferentes_e_nome_sem_letra_nao_falha() {
        let a = Icone::da_inicial("agenda", AZUL);
        let b = Icone::da_inicial("banco", AZUL);
        assert_ne!(a.frente, b.frente);
        for nome in ["", "___", "Ótica", "漢字"] {
            visiveis(&Icone::da_inicial(nome, AZUL).frente);
        }
    }

    #[test]
    fn imagem_cheia_ocupa_a_parte_visivel_e_estende_a_cor_do_canto() {
        let arte = RgbaImage::from_pixel(600, 400, Rgba([200, 30, 40, 255]));
        let icone = Icone::da_imagem(&arte).unwrap();
        assert_eq!(icone.fundo, [200, 30, 40]);
        let margem = (LADO - VISIVEL) / 2;
        assert_eq!(visiveis(&icone.frente), (margem, margem, VISIVEL, VISIVEL));
    }

    #[test]
    fn desenho_transparente_e_recortado_encolhido_e_ganha_fundo_que_aparece() {
        let com = |cor: [u8; 4]| {
            let mut arte = RgbaImage::new(1000, 1000);
            for y in 100..300 {
                for x in 100..900 {
                    arte.put_pixel(x, y, Rgba(cor));
                }
            }
            Icone::da_imagem(&arte).unwrap()
        };
        let escuro = com([10, 10, 10, 255]);
        assert_eq!(escuro.fundo, CLARO);
        let (_, _, l, a) = visiveis(&escuro.frente);
        assert_eq!((l, a), (DESENHO, DESENHO / 4));
        assert_eq!(com([255, 255, 255, 255]).fundo, ESCURO);
        assert!(Icone::da_imagem(&RgbaImage::new(64, 64)).is_none());
    }

    #[test]
    fn a_previa_tem_os_cantos_redondos() {
        let previa = Icone::da_inicial("loja", AZUL).previa(96);
        assert_eq!(previa.dimensions(), (96, 96));
        assert_eq!(previa.get_pixel(0, 0)[3], 0);
        assert_eq!(previa.get_pixel(48, 2)[3], 255);
    }

    #[test]
    fn o_arquivo_e_procurado_no_app_e_no_projeto() {
        let projeto = std::env::temp_dir().join(format!("aether-icone-{}", std::process::id()));
        let app = projeto.join("loja_app");
        std::fs::create_dir_all(&app).unwrap();
        assert_eq!(procurar(&app), None);
        std::fs::write(projeto.join(ARQUIVO), "não é imagem").unwrap();
        assert_eq!(procurar(&app), Some(projeto.join(ARQUIVO)));
        let erro = Icone::do_arquivo(&projeto.join(ARQUIVO)).unwrap_err();
        assert!(erro.contains("PNG"), "{erro}");
        let arte = RgbaImage::from_pixel(64, 64, Rgba([1, 2, 3, 255]));
        arte.save(app.join(ARQUIVO)).unwrap();
        assert_eq!(procurar(&app), Some(app.join(ARQUIVO)));
        assert_eq!(
            Icone::do_arquivo(&app.join(ARQUIVO)).unwrap().fundo,
            [1, 2, 3]
        );
        let _ = std::fs::remove_dir_all(&projeto);
    }
}
