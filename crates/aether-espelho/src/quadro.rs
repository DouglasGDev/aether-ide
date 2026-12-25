//! A cena do runtime em JSON: o celular desenha os mesmos retângulos e textos que a GPU.

use aether_runtime::Probe;
use aether_runtime::layout::RectF;
use aether_runtime::scene::Shape;
use serde_json::{Value, json};

fn caixa(r: RectF) -> Value {
    json!([r.x, r.y, r.width, r.height])
}

pub(crate) fn quadro(probe: &Probe) -> Value {
    let cena = probe.cena();
    let (largura, altura) = probe.tamanho();
    let quads: Vec<Value> = cena
        .quads
        .iter()
        .zip(&cena.quad_clips)
        .map(|(q, recorte)| {
            let forma = match q.shape {
                Shape::Rect => 0,
                Shape::Circle => 1,
                Shape::TriangleDown => 2,
                Shape::TriangleUp => 3,
            };
            json!({
                "r": caixa(q.rect), "f": q.fill, "raio": q.radius, "forma": forma,
                "bw": q.border_width, "b": q.border, "s": q.shadow,
                "c": recorte.map(caixa),
            })
        })
        .collect();
    let textos: Vec<Value> = cena
        .texts
        .iter()
        .zip(&cena.text_clips)
        .map(|(t, recorte)| {
            // A prévia avisa "executou f", mas aqui o código do autor não rodou.
            let texto = match t.text.strip_prefix("executou ") {
                Some(funcao) if t.key == "status" => format!("{funcao} só roda no app (F5)"),
                _ => t.text.clone(),
            };
            json!({
                "r": caixa(t.rect), "t": texto, "tam": t.size, "peso": t.weight,
                "f": t.color, "meio": t.center, "quebra": t.wrap, "topo": t.topo,
                "c": recorte.map(caixa),
            })
        })
        .collect();
    let campos: Vec<Value> = probe
        .campos()
        .into_iter()
        .map(|campo| {
            json!({
                "nome": campo.nome, "r": caixa(campo.rect), "texto": campo.texto,
                "varias": campo.varias_linhas,
            })
        })
        .collect();
    json!({
        "larg": largura, "alt": altura, "tela": probe.tela_atual(),
        "quads": quads, "textos": textos, "campos": campos,
    })
}
