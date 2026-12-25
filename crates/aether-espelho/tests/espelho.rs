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

/// No dedo, arrastar uma lista rola; arrastar o controle mexe o controle. Nenhum dos dois
/// pode apertar o que estava debaixo.
#[test]
fn arrastar_rola_sem_apertar_e_move_o_controle() {
    let mut doc = DesignDocument::new("Inicio");
    let mut rolagem = peca(ComponentType::ScrollView, "Lista", 0.0, 200.0);
    let mut botoes: Vec<ComponentNode> = (0..10)
        .map(|i| {
            let mut botao = peca(
                ComponentType::Button,
                &format!("Item{i}"),
                i as f32 * 60.0,
                44.0,
            );
            let texto = PropertyValue::String(format!("item {i}"));
            botao.properties.set("text", texto);
            botao.events.push(
                EventBinding::new(
                    botao.id,
                    "onClick",
                    EventHandler::CallFunction("abrir".into()),
                )
                .going_to(NavTarget::to("Depois", NavMode::Push)),
            );
            botao
        })
        .collect();
    rolagem.children.append(&mut botoes);
    let volume = peca(ComponentType::Slider, "Volume", 300.0, 30.0);
    doc.root.children = vec![rolagem, volume];

    let espelho = Espelho::ligar_em(Ipv4Addr::LOCALHOST, 47_930, "").unwrap();
    espelho.atualizar(Desenho {
        inicial: "Inicio".into(),
        atual: "Inicio".into(),
        telas: vec![
            ("Inicio".into(), doc),
            ("Depois".into(), tela("Depois", "x")),
        ],
        fontes: Vec::new(),
    });
    let mut celular = Celular {
        porta: espelho.porta(),
        chave: espelho.chave().to_string(),
        versao: 0,
    };
    let altura_de = |quadro: &Value, texto: &str| {
        quadro["textos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["t"] == texto)
            .and_then(|t| t["r"][1].as_f64())
            .unwrap()
    };
    let antes = altura_de(&celular.quadro(), "item 1");

    celular.gesto(r#"{"tipo":"baixo","x":100,"y":80}"#);
    celular.gesto(r#"{"tipo":"mover","x":100,"y":40}"#);
    celular.gesto(r#"{"tipo":"mover","x":100,"y":20}"#);
    let quadro = celular.gesto(r#"{"tipo":"cima","x":100,"y":20}"#);
    assert_eq!(quadro["tela"], "Inicio", "rolar não é tocar");
    assert!(altura_de(&quadro, "item 1") < antes - 30.0, "{quadro}");

    // O controle segue o dedo, inclusive para fora da própria altura.
    celular.gesto(r#"{"tipo":"baixo","x":20,"y":315}"#);
    let esquerda = celular.gesto(r#"{"tipo":"mover","x":40,"y":315}"#);
    let direita = celular.gesto(r#"{"tipo":"mover","x":190,"y":360}"#);
    celular.gesto(r#"{"tipo":"cima","x":190,"y":360}"#);
    assert_ne!(esquerda["quads"], direita["quads"]);
    assert_eq!(direita["tela"], "Inicio");

    // Um toque sem arrastar continua apertando.
    let quadro = celular.tocar(100.0, 20.0);
    assert_eq!(quadro["tela"], "Depois");
}

/// O celular acompanha a aba do editor: o **Voltar** (e o **Salvar** que volta) da tela
/// aberta assim precisa ter para onde ir. E o botão que só chama código não pode fingir
/// que rodou.
#[test]
fn voltar_funciona_na_tela_que_o_editor_abriu() {
    let mut ajustes = tela("Ajustes", "ajustes");
    let mut salvar = peca(ComponentType::Button, "Salvar", 200.0, 44.0);
    salvar.events.push(
        EventBinding::new(
            salvar.id,
            "onClick",
            EventHandler::CallFunction("salvar".into()),
        )
        .going_to(NavTarget::to("", NavMode::Back)),
    );
    let mut so_codigo = peca(ComponentType::Button, "Enviar", 260.0, 44.0);
    so_codigo.events.push(EventBinding::new(
        so_codigo.id,
        "onClick",
        EventHandler::CallFunction("enviar_on_click".into()),
    ));
    ajustes.root.children.push(salvar);
    ajustes.root.children.push(so_codigo);

    let espelho = Espelho::ligar_em(Ipv4Addr::LOCALHOST, 47_950, "").unwrap();
    let montar = |atual: &str| Desenho {
        inicial: "Inicio".into(),
        atual: atual.into(),
        telas: vec![
            ("Inicio".into(), tela("Inicio", "comeco")),
            ("Depois".into(), tela("Depois", "x")),
            ("Ajustes".into(), ajustes.clone()),
        ],
        fontes: Vec::new(),
    };
    let mut celular = Celular {
        porta: espelho.porta(),
        chave: espelho.chave().to_string(),
        versao: 0,
    };
    espelho.atualizar(montar("Inicio"));
    assert_eq!(celular.quadro()["tela"], "Inicio");
    // Trocou a aba no editor.
    espelho.atualizar(montar("Ajustes"));
    assert_eq!(celular.quadro()["tela"], "Ajustes");

    let quadro = celular.tocar(110.0, 282.0);
    assert!(
        textos(&quadro).contains(&"enviar_on_click só roda no app (F5)"),
        "{quadro}"
    );
    let quadro = celular.tocar(110.0, 222.0);
    assert_eq!(quadro["tela"], "Inicio", "Salvar volta: {quadro}");
}
