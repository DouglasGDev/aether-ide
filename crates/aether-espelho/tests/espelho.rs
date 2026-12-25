//! De ponta a ponta, pela rede, como o celular: pede o quadro, toca, e vê o que o editor
//! mudou.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};

use aether_core::{
    ComponentNode, ComponentType, DesignDocument, Dimension, EventBinding, EventHandler, NavMode,
    NavTarget, PropertyValue,
};
use aether_espelho::{Desenho, Espelho};
use serde_json::Value;

fn peca(tipo: ComponentType, nome: &str, y: f32, altura: f32) -> ComponentNode {
    let mut no = ComponentNode::new(tipo).with_name(nome);
    no.layout.x = 10.0;
    no.layout.y = y;
    no.layout.width = Dimension::Px(200.0);
    no.layout.height = Dimension::Px(altura);
    no
}

fn tela(nome: &str, titulo: &str) -> DesignDocument {
    let mut doc = DesignDocument::new(nome);
    let mut texto = peca(ComponentType::Text, "Titulo", 10.0, 24.0);
    texto
        .properties
        .set("text", PropertyValue::String(titulo.into()));
    let mut botao = peca(ComponentType::Button, "Seguir", 50.0, 44.0);
    let destino = if nome == "Inicio" { "Depois" } else { "Inicio" };
    botao.events.push(
        EventBinding::new(
            botao.id,
            "onClick",
            EventHandler::CallFunction("seguir".into()),
        )
        .going_to(NavTarget::to(destino, NavMode::Push)),
    );
    let campo = peca(ComponentType::TextInput, "Nome", 110.0, 44.0);
    doc.root.children = vec![texto, botao, campo];
    doc
}

fn desenho(titulo: &str, atual: &str) -> Desenho {
    Desenho {
        inicial: "Inicio".into(),
        atual: atual.into(),
        telas: vec![
            ("Inicio".into(), tela("Inicio", titulo)),
            ("Depois".into(), tela("Depois", "segunda")),
        ],
        fontes: Vec::new(),
    }
}

fn pedir(porta: u16, metodo: &str, alvo: &str, corpo: &str) -> (u16, String) {
    let mut conexao = TcpStream::connect(("127.0.0.1", porta)).unwrap();
    write!(
        conexao,
        "{metodo} {alvo} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{corpo}",
        corpo.len()
    )
    .unwrap();
    let mut resposta = String::new();
    conexao.read_to_string(&mut resposta).unwrap();
    let (cabecalho, corpo) = resposta.split_once("\r\n\r\n").unwrap();
    let codigo = cabecalho.split(' ').nth(1).unwrap().parse().unwrap();
    (codigo, corpo.to_string())
}

struct Celular {
    porta: u16,
    chave: String,
    versao: u64,
}

impl Celular {
    /// O próximo quadro diferente do que o aparelho já tem.
    fn quadro(&mut self) -> Value {
        let alvo = format!("/quadro?k={}&v={}", self.chave, self.versao);
        let (codigo, corpo) = pedir(self.porta, "GET", &alvo, "");
        assert_eq!(codigo, 200);
        let quadro: Value = serde_json::from_str(&corpo).unwrap();
        self.versao = quadro["v"].as_u64().unwrap_or(0);
        quadro
    }

    fn gesto(&mut self, corpo: &str) -> Value {
        let alvo = format!("/evento?k={}", self.chave);
        let (codigo, corpo) = pedir(self.porta, "POST", &alvo, corpo);
        assert_eq!(codigo, 200, "{corpo}");
        let quadro: Value = serde_json::from_str(&corpo).unwrap();
        self.versao = quadro["v"].as_u64().unwrap();
        quadro
    }

    fn tocar(&mut self, x: f32, y: f32) -> Value {
        self.gesto(&format!(r#"{{"tipo":"baixo","x":{x},"y":{y}}}"#));
        self.gesto(&format!(r#"{{"tipo":"cima","x":{x},"y":{y}}}"#))
    }
}

fn textos(quadro: &Value) -> Vec<&str> {
    quadro["textos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["t"].as_str())
        .collect()
}

#[test]
fn o_que_muda_no_editor_chega_e_o_toque_navega() {
    let espelho = Espelho::ligar_em(Ipv4Addr::LOCALHOST, 47_900, "").unwrap();
    espelho.atualizar(desenho("antes", "Inicio"));
    let mut celular = Celular {
        porta: espelho.porta(),
        chave: espelho.chave().to_string(),
        versao: 0,
    };
    let quadro = celular.quadro();
    assert_eq!(quadro["tela"], "Inicio");
    assert!(textos(&quadro).contains(&"antes"));

    // Editou no computador: o mesmo aparelho recebe o texto novo.
    espelho.atualizar(desenho("depois de editar", "Inicio"));
    let quadro = celular.quadro();
    assert!(textos(&quadro).contains(&"depois de editar"), "{quadro}");

    // Digitou no celular e navegou.
    let quadro = celular.gesto(r#"{"tipo":"texto","campo":"Nome","valor":"Ana"}"#);
    assert_eq!(quadro["campos"][0]["texto"], "Ana");
    let quadro = celular.tocar(110.0, 72.0);
    assert_eq!(quadro["tela"], "Depois");

    // Uma edição não devolve o aparelho à tela inicial.
    espelho.atualizar(desenho("mudou de novo", "Inicio"));
    celular.versao = 0;
    let quadro = celular.tocar(1.0, 600.0);
    assert_eq!(quadro["tela"], "Depois");
    // Voltando, o que foi digitado continua lá.
    let quadro = celular.tocar(110.0, 72.0);
    assert_eq!(quadro["tela"], "Inicio");
    assert_eq!(quadro["campos"][0]["texto"], "Ana");
    assert!(textos(&quadro).contains(&"mudou de novo"));

    // Trocar de aba no editor leva o celular junto.
    espelho.atualizar(desenho("mudou de novo", "Depois"));
    let quadro = celular.quadro();
    assert_eq!(quadro["tela"], "Depois");
    assert_eq!(espelho.conectados(), 1);
}

#[test]
fn sem_a_chave_nada_sai_e_a_chave_guardada_continua_valendo() {
    let primeiro = Espelho::ligar_em(Ipv4Addr::LOCALHOST, 47_920, "").unwrap();
    let chave = primeiro.chave().to_string();
    assert_eq!(chave.len(), 16);
    for alvo in ["/", "/quadro?v=0", "/quadro?k=errada&v=0"] {
        assert_eq!(pedir(primeiro.porta(), "GET", alvo, "").0, 403, "{alvo}");
    }
    assert_eq!(
        pedir(primeiro.porta(), "POST", "/evento?k=errada", "{}").0,
        403
    );
    let (codigo, pagina) = pedir(primeiro.porta(), "GET", &format!("/?k={chave}"), "");
    assert_eq!(codigo, 200);
    assert!(pagina.contains("<canvas"));
    assert!(primeiro.endereco("10.0.0.2").ends_with(&chave));
    assert!(aether_espelho::qr(primeiro.endereco("192.168.100.100").as_bytes()).is_some());
    drop(primeiro);
    let segundo = Espelho::ligar_em(Ipv4Addr::LOCALHOST, 47_920, &chave).unwrap();
    assert_eq!(segundo.chave(), chave);
}
