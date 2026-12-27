use std::io::{Cursor, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

use super::*;

fn pasta(nome: &str) -> PathBuf {
    let pasta = std::env::temp_dir().join(format!("aether-agente-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).unwrap();
    pasta
}

/// Uma mesa com um app novo em `pasta`.
fn com_app(pasta: &Path) -> ferramentas::Mesa {
    let mut mesa = ferramentas::Mesa::nova(None);
    usar(
        &mut mesa,
        "app_criar",
        json!({ "pasta": pasta, "nome": "Minha Loja" }),
    );
    mesa
}

fn usar(mesa: &mut ferramentas::Mesa, nome: &str, pedido: Value) -> String {
    match mesa.executar(nome, &pedido) {
        Ok(resposta) => resposta.texto,
        Err(erro) => panic!("{nome} {pedido}: {erro}"),
    }
}

fn recusar(mesa: &mut ferramentas::Mesa, nome: &str, pedido: Value) -> String {
    match mesa.executar(nome, &pedido) {
        Ok(resposta) => panic!("{nome} {pedido} devia recusar: {}", resposta.texto),
        Err(erro) => erro,
    }
}

/// A conversa inteira pelo protocolo: linhas entram, linhas saem, e só o que tem `id` responde.
#[test]
fn a_conversa_mcp_responde_uma_linha_por_pedido() {
    let base = pasta("conversa");
    let pedidos = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"app_ver"}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"app_criar",
            "arguments":{"pasta":base,"nome":"Loja"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nao_existe"}}),
        json!({"jsonrpc":"2.0","id":6,"method":"outra/coisa"}),
    ];
    let mut entrada: String = pedidos.iter().map(|p| format!("{p}\n")).collect();
    entrada.push_str("isto não é json\n");
    let mut saida = Vec::new();
    atender(Cursor::new(entrada), &mut saida, None).unwrap();
    let respostas: Vec<Value> = String::from_utf8(saida)
        .unwrap()
        .lines()
        .map(|linha| serde_json::from_str(linha).unwrap())
        .collect();

    assert_eq!(respostas.len(), 7, "a notificação não responde");
    assert_eq!(respostas[0]["result"]["protocolVersion"], "2025-03-26");
    let ferramentas = respostas[1]["result"]["tools"].as_array().unwrap();
    for ferramenta in ferramentas {
        let nome = ferramenta["name"].as_str().unwrap();
        assert!(ferramentas::existe(nome), "{nome} é listada e recusada");
        assert_eq!(ferramenta["inputSchema"]["type"], "object");
    }
    // Sem projeto, o erro vai para o modelo ler, com o que fazer.
    assert_eq!(respostas[2]["result"]["isError"], true);
    assert!(respostas[2].to_string().contains("app_criar"));
    assert_eq!(respostas[3]["result"]["structuredContent"]["nome"], "Loja");
    assert_eq!(respostas[4]["error"]["code"], -32602);
    assert_eq!(respostas[5]["error"]["code"], -32601);
    assert_eq!(respostas[6]["error"]["code"], -32700);
    let _ = std::fs::remove_dir_all(base);
}

/// O caminho de um agente de verdade: do nada a um app de duas telas que passa na sonda.
#[test]
fn o_agente_monta_um_app_que_navega() {
    let base = pasta("monta");
    let mut mesa = com_app(&base);
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"criar","tela":"Pedido"}),
    );
    let feito = usar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"TelaPrincipal","componentes":[
            {"tipo":"Text","nome":"Titulo","texto":"Minha loja","classes":"title"},
            {"tipo":"botão","nome":"BotaoPedir","texto":"Pedir","eventos":[{"ir_para":"pedido"}]},
            {"tipo":"Container","nome":"Cartao","largura":312,"altura":120,"filhos":[
                {"tipo":"Text","texto":"Aberto até as 18h"}]},
        ]}),
    );
    // Sem x e y, cada peça ficou embaixo da anterior.
    assert!(feito.contains("Titulo (Text) x=24 y=24"), "{feito}");
    assert!(feito.contains("BotaoPedir (Button) x=24 y=68"), "{feito}");
    assert!(feito.contains("Text1 (Text) x=24 y=24"), "{feito}");
    assert!(!feito.contains("Para corrigir"), "{feito}");
    usar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"Pedido","componentes":[
            {"tipo":"Button","nome":"Voltar","texto":"Voltar","eventos":[{"voltar":true}]}]}),
    );
    usar(
        &mut mesa,
        "app_alterar",
        json!({"tela":"TelaPrincipal","componente":"Titulo","texto":"Loja da Ana","y":32}),
    );
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"aparencia","tema":"oceano","modo":"escuro"}),
    );
    let visto = usar(&mut mesa, "app_ver", json!({"tela":"telaprincipal"}));
    assert!(visto.contains("text=\"Loja da Ana\""), "{visto}");
    assert!(visto.contains("y=32"), "{visto}");

    let laudo = usar(&mut mesa, "app_conferir", json!({}));
    assert!(laudo.contains("Nada bloqueia"), "{laudo}");
    assert!(laudo.contains("Ações declaradas: 2"), "{laudo}");

    // Outro processo, começando do disco, vê o mesmo app — e o código sai dele.
    let mut outra = ferramentas::Mesa::nova(Some(base.join("minha_loja.aetherproj")));
    assert!(usar(&mut outra, "app_ver", json!({})).contains("Pedido · 1 componentes"));
    usar(&mut outra, "app_gerar", json!({}));
    assert!(base.join("minha_loja_app/src/handlers.rs").is_file());
    let _ = std::fs::remove_dir_all(base);
}

/// Um pedido errado não deixa rastro: a tela no disco continua igual, byte por byte.
#[test]
fn pedido_recusado_nao_grava_nada() {
    let base = pasta("recusa");
    let mut mesa = com_app(&base);
    usar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"TelaPrincipal","componentes":[{"tipo":"Button","nome":"Ok"}]}),
    );
    let tela = base.join("tela_principal.aether");
    let antes = std::fs::read(&tela).unwrap();
    let com = |peca: Value| json!({"tela":"TelaPrincipal","componentes":[{"tipo":"Text"}, peca]});
    for (pedido, motivo) in [
        (com(json!({"tipo":"Foguete"})), "Foguete"),
        (com(json!({"tipo":"Text","nome":"Ok"})), "já existe"),
        (com(json!({"tipo":"Text","nome":"dois nomes"})), "inválido"),
        (
            com(json!({"tipo":"Text","cor":"azul"})),
            "campo desconhecido",
        ),
        (
            com(json!({"tipo":"Text","propriedades":{"brilho":1}})),
            "propriedade desconhecida",
        ),
        (com(json!({"tipo":"Text","largura":-3})), "maior que zero"),
        (com(json!({"tipo":"TabPage"})), "PageControl"),
        (
            com(json!({"tipo":"Button","eventos":[{"ir_para":"Lua"}]})),
            "Lua",
        ),
        (
            com(json!({"tipo":"Switch","eventos":[{"evento":"onClick","funcao":"a"}]})),
            "onChange",
        ),
    ] {
        let erro = recusar(&mut mesa, "app_adicionar", pedido);
        assert!(erro.contains(motivo), "{erro}");
    }
    let erro = recusar(
        &mut mesa,
        "app_alterar",
        json!({"tela":"TelaPrincipal","componente":"Ok","propriedades":{"enabled":"sim"}}),
    );
    assert!(erro.contains("outro tipo"), "{erro}");
    // "componente" vazio não pode virar "apague a tela inteira".
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"criar","tela":"Outra"}),
    );
    for vazio in [json!(""), json!("  "), json!(3)] {
        recusar(
            &mut mesa,
            "app_apagar",
            json!({"tela":"TelaPrincipal","componente":vazio}),
        );
    }
    assert_eq!(std::fs::read(&tela).unwrap(), antes);
    let sobras = std::fs::read_dir(&base)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|e| e == "tmp")
        })
        .count();
    assert_eq!(sobras, 0, "sobrou arquivo de gravação");
    let _ = std::fs::remove_dir_all(base);
}

/// Um manifesto vindo de fora não abre porta para o resto do disco, e uma tela que não abre
/// nunca é tratada como vazia.
#[test]
fn a_tela_fora_da_pasta_e_a_tela_estragada_sao_recusadas() {
    let base = pasta("fora");
    let mut mesa = com_app(&base);
    let manifesto = base.join("minha_loja.aetherproj");
    let bom = std::fs::read_to_string(&manifesto).unwrap();
    for fora in [
        "../segredo.aether",
        "C:/segredo.aether",
        "/etc/segredo.aether",
        "",
    ] {
        std::fs::write(&manifesto, bom.replace("tela_principal.aether", fora)).unwrap();
        recusar(&mut mesa, "app_ver", json!({}));
    }
    std::fs::write(&manifesto, bom).unwrap();
    let tela = base.join("tela_principal.aether");
    std::fs::write(&tela, "(quebrada").unwrap();
    recusar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"TelaPrincipal","componentes":[{"tipo":"Text"}]}),
    );
    assert_eq!(std::fs::read_to_string(&tela).unwrap(), "(quebrada");
    let _ = std::fs::remove_dir_all(base);
}

/// Renomear leva junto os botões, e apagar uma tela não apaga nem reaproveita o arquivo dela.
#[test]
fn renomear_segue_os_botoes_e_a_tela_apagada_fica_no_disco() {
    let base = pasta("renomeia");
    let mut mesa = com_app(&base);
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"criar","tela":"Pedido"}),
    );
    usar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"TelaPrincipal","componentes":[
            {"tipo":"Button","nome":"Ir","eventos":[{"ir_para":"Pedido"}]}]}),
    );
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"renomear","tela":"Pedido","novo_nome":"Carrinho"}),
    );
    let visto = usar(&mut mesa, "app_ver", json!({"tela":"TelaPrincipal"}));
    assert!(
        visto.contains("Carrinho") && !visto.contains("Pedido"),
        "{visto}"
    );

    let aviso = usar(&mut mesa, "app_apagar", json!({"tela":"Carrinho"}));
    assert!(aviso.contains("TelaPrincipal"), "{aviso}");
    let guardada = base.join("carrinho.aether");
    let antes = std::fs::read(&guardada).unwrap();
    usar(
        &mut mesa,
        "app_tela",
        json!({"acao":"criar","tela":"Carrinho"}),
    );
    assert_eq!(
        std::fs::read(&guardada).unwrap(),
        antes,
        "a tela velha foi gravada por cima"
    );
    assert!(base.join("carrinho_2.aether").is_file());
    let _ = std::fs::remove_dir_all(base);
}

/// A prévia acompanha o disco, venha a mudança do agente ou da janela da IDE.
#[test]
fn a_previa_mostra_o_que_muda_no_disco() {
    let base = pasta("previa");
    let mut mesa = com_app(&base);
    let resposta = mesa.executar("app_previa", &json!({})).ok().unwrap();
    let endereco = resposta.dados.unwrap()["endereco"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(endereco.starts_with("http://127.0.0.1:"), "{endereco}");
    let (servidor, chave) = endereco["http://".len()..].split_once("/?k=").unwrap();
    let quadro = || {
        let mut conexao = TcpStream::connect(servidor).unwrap();
        write!(
            conexao,
            "GET /quadro?k={chave}&v=0 HTTP/1.1\r\nHost: x\r\n\r\n"
        )
        .unwrap();
        let mut corpo = String::new();
        conexao.read_to_string(&mut corpo).unwrap();
        corpo
    };
    let esperar = |texto: &str| {
        let limite = Instant::now() + Duration::from_secs(8);
        while !quadro().contains(texto) {
            assert!(Instant::now() < limite, "\"{texto}\" não chegou na prévia");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    usar(
        &mut mesa,
        "app_adicionar",
        json!({"tela":"TelaPrincipal","componentes":[{"tipo":"Text","nome":"Oi","texto":"ola agente"}]}),
    );
    esperar("ola agente");
    // Uma gravação pela metade deixa o último desenho bom; a próxima boa entra.
    let tela = base.join("tela_principal.aether");
    let bom = std::fs::read_to_string(&tela).unwrap();
    std::fs::write(&tela, "(").unwrap();
    std::thread::sleep(Duration::from_millis(700));
    assert!(quadro().contains("ola agente"));
    std::fs::write(&tela, bom.replace("ola agente", "ola janela")).unwrap();
    esperar("ola janela");
    // Pedir de novo devolve a mesma prévia, não outra porta.
    let outra = mesa.executar("app_previa", &json!({})).ok().unwrap();
    assert_eq!(outra.dados.unwrap()["endereco"], endereco);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn o_anuncio_diz_onde_a_ide_esta() {
    let base = pasta("anuncio");
    anunciar(&base);
    let texto = std::fs::read_to_string(base.join("instalada.json")).unwrap();
    let anuncio: Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(
        Path::new(anuncio["programa"].as_str().unwrap()),
        std::env::current_exe().unwrap()
    );
    assert_eq!(anuncio["versao"], env!("CARGO_PKG_VERSION"));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn a_logica_e_escrita_uma_funcao_por_vez() {
    let base = pasta("codigo");
    let mut mesa = com_app(&base);
    let tela = aether_core::AppProject::new("Minha Loja").start;
    usar(
        &mut mesa,
        "app_adicionar",
        json!({ "tela": tela, "componentes": [
            { "tipo": "Button", "nome": "Salvar", "x": 20, "y": 20, "largura": 200, "altura": 48,
              "eventos": [{ "funcao": "salvar_pedido" }] },
            { "tipo": "Button", "nome": "Limpar", "x": 20, "y": 90, "largura": 200, "altura": 48,
              "eventos": [{ "funcao": "limpar" }] },
        ]}),
    );
    let lista = usar(&mut mesa, "app_ver", json!({ "codigo": true }));
    assert!(
        lista.contains("salvar_pedido") && lista.contains("vazia"),
        "{lista}"
    );

    // Só o corpo: a assinatura é a que o app chama, e a vizinha continua onde estava.
    usar(
        &mut mesa,
        "app_codigo",
        json!({ "funcao": "salvar_pedido", "codigo": "if true {\n    app.message(\"Salvo }\");\n}" }),
    );
    let lida = usar(&mut mesa, "app_ver", json!({ "funcao": "salvar_pedido" }));
    assert!(
        lida.starts_with("pub fn salvar_pedido(app: &mut App) {"),
        "{lida}"
    );
    assert!(lida.contains("Salvo }"));
    let lista = usar(&mut mesa, "app_ver", json!({ "codigo": true }));
    assert!(
        lista.contains("limpar") && lista.contains("chamada por"),
        "{lista}"
    );

    // Uma chave a menos engoliria o resto do arquivo.
    let arquivo = base.join("minha_loja_app/src/handlers.rs");
    let antes = std::fs::read_to_string(&arquivo).unwrap();
    for codigo in [
        "if true {",
        "pub fn salvar_pedido(app: &mut App) {}\npub fn limpar(app: &mut App) {}",
        "pub fn outra(app: &mut App) {}",
        "fn salvar_pedido(app: &mut App) {}",
    ] {
        recusar(
            &mut mesa,
            "app_codigo",
            json!({ "funcao": "salvar_pedido", "codigo": codigo }),
        );
    }
    recusar(
        &mut mesa,
        "app_codigo",
        json!({ "funcao": "a b", "codigo": "()" }),
    );
    recusar(&mut mesa, "app_codigo", json!({ "codigo": "()" }));
    recusar(&mut mesa, "app_ver", json!({ "funcao": "nao_ha" }));
    assert_eq!(std::fs::read_to_string(&arquivo).unwrap(), antes);

    // Uma função que ninguém chama entra, e o recado diz o que falta.
    let nova = usar(
        &mut mesa,
        "app_codigo",
        json!({ "funcao": "somar", "codigo": "/// Soma.\npub fn somar(app: &mut App) {\n    app.vibrar(80);\n}" }),
    );
    assert!(nova.contains("Nenhum componente"), "{nova}");
    // Gerar o app não toca no que foi escrito.
    usar(&mut mesa, "app_gerar", json!({}));
    let depois = std::fs::read_to_string(&arquivo).unwrap();
    assert!(depois.contains("Salvo }") && depois.contains("/// Soma."));
    assert_eq!(depois.matches("fn salvar_pedido(").count(), 1);
    let _ = std::fs::remove_dir_all(base);
}

/// Visto numa conversa: "Barbearia do Zé" com largura automática saía "Barbearia d".
#[test]
fn o_texto_que_nao_cabe_e_avisado_com_a_largura_que_serve() {
    let base = pasta("texto");
    let mut mesa = com_app(&base);
    let tela = aether_core::AppProject::new("Minha Loja").start;
    let posto = usar(
        &mut mesa,
        "app_adicionar",
        json!({ "tela": tela, "componentes": [
            { "tipo": "Text", "nome": "Titulo", "texto": "Barbearia do Zé", "classes": "title",
              "x": 20, "y": 20, "largura": "auto", "altura": "auto" },
            { "tipo": "Text", "nome": "Curto", "texto": "Oi", "x": 20, "y": 90 },
        ]}),
    );
    assert!(
        posto.contains("o texto de Titulo não cabe em 120x40"),
        "{posto}"
    );
    assert!(!posto.contains("Curto não cabe"), "{posto}");
    let largo = usar(
        &mut mesa,
        "app_alterar",
        json!({ "tela": tela, "componente": "Titulo", "largura": 300 }),
    );
    assert!(!largo.contains("não cabe"), "{largo}");
    // Nos exemplos da casa, que estão certos na tela, nenhum aviso falso.
    for exemplo in ["cafe/cafe", "loja/loja", "vitrine/vitrine"] {
        let projeto = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../examples/{exemplo}.aetherproj"));
        let dito = usar(&mut mesa, "app_conferir", json!({ "projeto": projeto }));
        assert!(!dito.contains("não cabe"), "{exemplo}: {dito}");
    }
    let _ = std::fs::remove_dir_all(base);
}
