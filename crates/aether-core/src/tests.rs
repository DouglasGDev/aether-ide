use crate::*;

#[test]
fn loaded_ids_do_not_collide_with_new_components() {
    let mut doc = DesignDocument::default();
    doc.root.id = ComponentId(1_000_000_000_000);
    let loaded = DesignDocument::from_ron(&doc.to_ron().unwrap()).unwrap();
    let node = ComponentNode::new(ComponentType::Button);
    assert!(node.id.0 > loaded.root.id.0);
}

#[test]
fn duplicate_ids_and_invalid_viewports_are_rejected_on_load() {
    let mut doc = DesignDocument::default();
    let mut child = ComponentNode::new(ComponentType::Button);
    child.id = doc.root.id;
    doc.root.children.push(child);
    assert!(DesignDocument::from_ron(&doc.to_ron().unwrap()).is_err());
    doc.root.children.clear();
    doc.metadata.target_width = f32::NAN;
    assert!(DesignDocument::from_ron(&doc.to_ron().unwrap()).is_err());
    doc.metadata.target_width = 360.0;
    doc.version = 99;
    assert!(DesignDocument::from_ron(&doc.to_ron().unwrap()).is_err());
}

#[test]
fn repeated_saves_are_deterministic() {
    let mut first = PropertyMap::new();
    first.set("z", PropertyValue::Number(1.0));
    first.set("a", PropertyValue::Number(2.0));
    let mut second = PropertyMap::new();
    second.set("a", PropertyValue::Number(2.0));
    second.set("z", PropertyValue::Number(1.0));
    assert_eq!(
        ron::to_string(&first).unwrap(),
        ron::to_string(&second).unwrap()
    );
}

#[test]
fn unicode_hex_color_is_rejected_without_panicking() {
    assert!(Color::from_hex("aébcd").is_none());
}

#[test]
fn create_empty_document() {
    let doc = DesignDocument::new("TestScreen");
    assert_eq!(doc.name, "TestScreen");
    assert_eq!(doc.version, 1);
    assert_eq!(doc.root.component_type, ComponentType::Container);
    assert!(doc.root.children.is_empty());
    assert!(doc.event_bindings.is_empty());
}

#[test]
fn default_document_metadata() {
    let doc = DesignDocument::default();
    assert_eq!(doc.name, "Untitled");
    assert_eq!(doc.metadata.target_width, 360.0);
    assert_eq!(doc.metadata.target_height, 640.0);
}

#[test]
fn build_component_tree() {
    let doc = DesignDocument::new("Login").with_root(
        ComponentNode::new(ComponentType::Container)
            .with_name("root")
            .with_child(
                ComponentNode::new(ComponentType::Text)
                    .with_name("title")
                    .with_property("text", PropertyValue::String("Bem-vindo".into())),
            )
            .with_child(
                ComponentNode::new(ComponentType::Button)
                    .with_name("btn_login")
                    .with_property("label", PropertyValue::String("Entrar".into())),
            ),
    );

    assert_eq!(doc.root.children.len(), 2);
    assert_eq!(doc.root.children[0].component_type, ComponentType::Text);
    assert_eq!(doc.root.children[1].component_type, ComponentType::Button);
    assert_eq!(doc.root.children[0].name.as_deref(), Some("title"));
}

#[test]
fn property_map_operations() {
    let mut props = PropertyMap::new();
    assert!(props.is_empty());

    props.set("text", PropertyValue::String("hello".into()));
    props.set("size", PropertyValue::Number(16.0));
    props.set("visible", PropertyValue::Boolean(true));

    assert_eq!(props.len(), 3);
    assert_eq!(
        props.get("text"),
        Some(&PropertyValue::String("hello".into()))
    );
    assert_eq!(props.get("size"), Some(&PropertyValue::Number(16.0)));

    let removed = props.remove("text");
    assert_eq!(removed, Some(PropertyValue::String("hello".into())));
    assert_eq!(props.len(), 2);
    assert_eq!(props.get("text"), None);
}

#[test]
fn color_from_hex() {
    let c = Color::from_hex("#FF0000").unwrap();
    assert!((c.r - 1.0).abs() < 0.01);
    assert!(c.g.abs() < 0.01);
    assert!(c.b.abs() < 0.01);
    assert!((c.a - 1.0).abs() < 0.01);

    let c2 = Color::from_hex("#00FF0080").unwrap();
    assert!(c2.r.abs() < 0.01);
    assert!((c2.g - 1.0).abs() < 0.01);
    assert!((c2.a - 0.502).abs() < 0.01);

    assert!(Color::from_hex("invalid").is_none());
    assert!(Color::from_hex("#GG0000").is_none());
}

#[test]
fn cor_hex_usa_os_canais_srgb_do_documento() {
    let color = Color::from_hex("#11685F").unwrap();
    assert_eq!(color.to_rgba_bytes(), [17, 104, 95, 255]);
    assert_eq!(color.to_hex(), "#11685F");
    assert_eq!(Color::from_rgba_bytes(color.to_rgba_bytes()), color);
    let tinted = Color::from_hex("#11685F80").unwrap();
    assert_eq!(tinted.to_hex(), "#11685F80");
}

#[test]
fn serialize_deserialize_roundtrip() {
    let mut doc = DesignDocument::new("TestScreen");
    doc.root = ComponentNode::new(ComponentType::Container)
        .with_name("root")
        .with_child(
            ComponentNode::new(ComponentType::Text)
                .with_name("label")
                .with_property("text", PropertyValue::String("Hello".into()))
                .with_property("font_size", PropertyValue::Number(24.0)),
        )
        .with_child(
            ComponentNode::new(ComponentType::Button)
                .with_name("btn")
                .with_property("label", PropertyValue::String("Click".into())),
        );

    let ron_str = doc.to_ron().expect("serialize");
    let restored = DesignDocument::from_ron(&ron_str).expect("deserialize");

    assert_eq!(restored.name, "TestScreen");
    assert_eq!(restored.root.children.len(), 2);
    assert_eq!(
        restored.root.children[0].component_type,
        ComponentType::Text
    );
    assert_eq!(
        restored.root.children[0].properties.get("text"),
        Some(&PropertyValue::String("Hello".into()))
    );
    assert_eq!(
        restored.root.children[1].properties.get("label"),
        Some(&PropertyValue::String("Click".into()))
    );
}

#[test]
fn layout_constraints_default() {
    let layout = LayoutConstraints::default();
    assert_eq!(layout.width, Dimension::Auto);
    assert_eq!(layout.height, Dimension::Auto);
    assert_eq!(layout.margin, Edges::zero());
    assert_eq!(layout.padding, Edges::zero());
    assert_eq!(layout.gap, 0.0);
}

#[test]
fn supported_events_per_component() {
    let btn_events = supported_events_for("Button");
    assert!(btn_events.contains(&"onClick"));
    assert!(btn_events.contains(&"onLongPress"));

    let input_events = supported_events_for("TextInput");
    assert!(input_events.contains(&"onChange"));
    assert!(input_events.contains(&"onSubmit"));

    let unknown_events = supported_events_for("Unknown");
    assert!(unknown_events.contains(&"onClick"));
}

#[test]
fn component_visibility() {
    let mut node = ComponentNode::new(ComponentType::Text);
    assert!(node.visible);
    node.visible = false;
    assert!(!node.visible);
}

#[test]
fn custom_component_type() {
    let node = ComponentNode::new(ComponentType::Custom("MyWidget".into()));
    assert_eq!(
        node.component_type,
        ComponentType::Custom("MyWidget".into())
    );
}

#[test]
fn ancora_direita_empurra_e_ancoras_opostas_esticam() {
    let filho = BoxF::new(200.0, 40.0, 120.0, 40.0);
    let design = BoxF::new(0.0, 0.0, 360.0, 640.0);

    let solta = Anchors::default();
    assert_eq!(
        solta.apply(filho, design, BoxF::new(0.0, 0.0, 560.0, 640.0)),
        filho
    );

    let direita = Anchors {
        right: true,
        ..Anchors::default()
    };
    let movida = direita.apply(filho, design, BoxF::new(0.0, 0.0, 560.0, 640.0));
    assert_eq!((movida.x, movida.width), (400.0, 120.0));

    let largo = Anchors {
        left: true,
        right: true,
        ..Anchors::default()
    }
    .apply(filho, design, BoxF::new(0.0, 0.0, 560.0, 640.0));
    assert_eq!((largo.x, largo.width), (200.0, 320.0));

    // Pai encolhe 100 px de altura: o que ancora embaixo sobe junto.
    let baixo = Anchors {
        bottom: true,
        ..Anchors::default()
    }
    .apply(filho, design, BoxF::new(0.0, 0.0, 360.0, 540.0));
    assert_eq!((baixo.y, baixo.height), (-60.0, 40.0));
    assert!(Anchors::default().is_none());
    assert!(direita.is_some());
}

#[test]
fn ancora_move_junto_com_o_pai_deslocado() {
    let filho = BoxF::new(240.0, 600.0, 80.0, 24.0);
    let design = BoxF::new(20.0, 20.0, 360.0, 640.0);
    // Pai desloca (40, 20) e cresce (100, 0): ainda encostado embaixo e à direita.
    let atual = BoxF::new(60.0, 40.0, 460.0, 640.0);
    let resolvido = Anchors {
        right: true,
        bottom: true,
        ..Anchors::default()
    }
    .apply(filho, design, atual);
    assert_eq!((resolvido.x, resolvido.y), (380.0, 620.0));
}

#[test]
fn ancora_nao_aparece_no_documento_para_sem_ela() {
    let mut doc = DesignDocument::default();
    let node = ComponentNode::new(ComponentType::Button);
    doc.root.children.push(node);
    let ron = doc.to_ron().unwrap();
    assert!(!ron.contains("anchors"));
    let mut doc = DesignDocument::default();
    let mut node = ComponentNode::new(ComponentType::Button);
    node.anchors.left = true;
    node.anchors.right = true;
    doc.root.children.push(node);
    let escrito = doc.to_ron().unwrap();
    assert!(escrito.contains("anchors"));
    let loaded = DesignDocument::from_ron(&escrito).unwrap();
    let child = &loaded.root.children[0];
    assert!(child.anchors.left && child.anchors.right && !child.anchors.bottom);
}

#[test]
fn renew_troca_ids_e_remonta_referencias_internas() {
    use std::collections::HashSet;

    let mut pai = ComponentNode::new(ComponentType::Container).with_name("Grupo");
    let mut filho = ComponentNode::new(ComponentType::Button).with_name("Ok");
    filho.events.push(EventBinding {
        source: pai.id,
        event_name: "onClick".into(),
        handler: EventHandler::SetProperty(
            filho.id,
            "checked".into(),
            PropertyValue::Boolean(true),
        ),
        nav: None,
        cursor: None,
    });
    let (id_pai, id_filho) = (pai.id, filho.id);
    pai.children.push(filho);

    pai.renew();

    assert_ne!(pai.id, id_pai);
    assert_ne!(pai.children[0].id, id_filho);
    let mut ids = HashSet::new();
    fn walk(node: &ComponentNode, ids: &mut HashSet<ComponentId>) {
        assert!(ids.insert(node.id), "id repetido no subtree");
        for child in &node.children {
            walk(child, ids);
        }
    }
    walk(&pai, &mut ids);
    let binding = &pai.children[0].events[0];
    assert_eq!(binding.source, pai.id);
    assert!(matches!(
        binding.handler,
        EventHandler::SetProperty(alvo, _, _) if alvo == pai.children[0].id
    ));
}

#[test]
fn composite_desfaz_tudo_em_um_passo() {
    let mut doc = DesignDocument::new("Tela");
    let mut history = CommandHistory::new();
    let um = ComponentNode::new(ComponentType::Button).with_name("Um");
    let dois = ComponentNode::new(ComponentType::Button).with_name("Dois");
    let (id_um, id_dois) = (um.id, dois.id);
    let partes = vec![
        Box::new(AddComponentCommand::new(None, um, 0)) as Box<dyn Command>,
        Box::new(AddComponentCommand::new(None, dois, 1)) as Box<dyn Command>,
    ];
    history.execute(
        Box::new(CompositeCommand::new("Colar componentes", partes)),
        &mut doc,
    );
    assert_eq!(doc.root.children.len(), 2);
    assert_eq!(history.undo_count(), 1);
    assert!(history.undo(&mut doc));
    assert!(doc.root.children.is_empty());
    assert!(history.redo(&mut doc));
    assert_eq!(doc.root.children.len(), 2);
    assert!(doc.root.find(id_um).is_some() && doc.root.find(id_dois).is_some());
}

#[test]
fn a_navegacao_da_acao_sobrevive_ao_arquivo() {
    let mut doc = DesignDocument::new("Tela");
    let mut botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
    botao.events.push(EventBinding {
        source: botao.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("entrar_on_click".into()),
        nav: Some(NavTarget::to("Cadastro", NavMode::Push)),
        cursor: None,
    });
    let id = botao.id;
    doc.root.children.push(botao);
    let texto = doc.to_ron().unwrap();
    assert!(texto.contains("nav:") && texto.contains("Cadastro"));
    let lido = DesignDocument::from_ron(&texto).unwrap();
    let alvo = lido.root.find(id).unwrap();
    let binding = &alvo.events[0];
    assert_eq!(binding.nav.as_ref().unwrap().mode, NavMode::Push);
    assert_eq!(binding.nav.as_ref().unwrap().screen, "Cadastro");
    // sem destino, o arquivo continua igual ao de sempre
    let mut so_codigo = DesignDocument::new("Tela");
    let mut outro = ComponentNode::new(ComponentType::Button).with_name("Ok");
    outro.events.push(EventBinding {
        source: outro.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("ok_on_click".into()),
        nav: None,
        cursor: None,
    });
    so_codigo.root.children.push(outro);
    assert!(!so_codigo.to_ron().unwrap().contains("nav:"));
    assert!(DesignDocument::from_ron(&so_codigo.to_ron().unwrap()).is_ok());
}

#[test]
fn o_fluxo_do_app_lista_as_acoes_em_ordem_de_arvore() {
    let mut doc = DesignDocument::new("Tela");
    let mut grupo = ComponentNode::new(ComponentType::Container).with_name("Rodape");
    let mut voltar = ComponentNode::new(ComponentType::Button).with_name("Voltar");
    voltar.events.push(EventBinding {
        source: voltar.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("voltar_on_click".into()),
        nav: Some(NavTarget::back()),
        cursor: None,
    });
    grupo.children.push(voltar);
    let mut entrar = ComponentNode::new(ComponentType::Button).with_name("Entrar");
    entrar.events.push(EventBinding {
        source: entrar.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("entrar_on_click".into()),
        nav: Some(NavTarget::to("Cadastro", NavMode::Replace)),
        cursor: None,
    });
    let neutro = ComponentNode::new(ComponentType::Text).with_name("Titulo");
    doc.root.children.push(entrar);
    doc.root.children.push(neutro);
    doc.root.children.push(grupo);
    let flows = nav_flows(&doc);
    assert_eq!(flows.len(), 2, "so quem tem destino aparece");
    assert_eq!(flows[0].component, "Entrar");
    assert_eq!(flows[0].event, "onClick");
    assert_eq!(flows[0].target.target(), Some("Cadastro"));
    assert_eq!(flows[1].component, "Voltar");
    assert_eq!(flows[1].target.target(), None, "voltar nao nomeia tela");
}

#[test]
fn o_projeto_aponta_o_botao_que_vai_para_tela_inexistente() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Cadastro");
    let mut doc = DesignDocument::new("TelaPrincipal");
    let mut botao = ComponentNode::new(ComponentType::Button).with_name("Entrar");
    botao.events.push(EventBinding {
        source: botao.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("entrar_on_click".into()),
        nav: Some(NavTarget::to("Pagamento", NavMode::Replace)),
        cursor: None,
    });
    let mut voltar = ComponentNode::new(ComponentType::Button).with_name("Cancelar");
    voltar.events.push(EventBinding {
        source: voltar.id,
        event_name: "onClick".into(),
        handler: EventHandler::CallFunction("cancelar_on_click".into()),
        nav: Some(NavTarget::back()),
        cursor: None,
    });
    doc.root.children.push(botao);
    doc.root.children.push(voltar);
    let flows = nav_flows(&doc);
    let quebrados = projeto.dangling_navs(&flows);
    assert_eq!(quebrados.len(), 1);
    assert_eq!(quebrados[0].component, "Entrar");
    assert_eq!(quebrados[0].target.screen, "Pagamento");
    projeto.add_screen("Pagamento");
    assert!(projeto.dangling_navs(&flows).is_empty());
}

#[test]
fn projeto_novo_comeca_com_a_tela_principal() {
    let projeto = AppProject::new("Pedido");
    assert_eq!(projeto.name, "Pedido");
    assert_eq!(projeto.screens.len(), 1);
    assert_eq!(projeto.start, "TelaPrincipal");
    assert_eq!(
        projeto.file_of("TelaPrincipal"),
        Some("tela_principal.aether")
    );
    assert!(projeto.is_start("TelaPrincipal"));
    assert!(projeto.validate().is_ok());
}

#[test]
fn adicionar_tela_da_nome_e_arquivo_livres() {
    let mut projeto = AppProject::new("App");
    let uma = projeto.add_screen("Pedido");
    let duas = projeto.add_screen("Pedido");
    assert_eq!(uma.name, "Pedido");
    assert_eq!(duas.name, "Pedido2");
    assert_eq!(duas.file, "pedido2.aether");
    // Um arquivo já ocupado por outra tela empurra o sufixo do caminho.
    projeto.screens[0].file = "pedido3.aether".into();
    let tres = projeto.add_screen("Pedido");
    assert_eq!(tres.name, "Pedido3");
    assert_eq!(tres.file, "pedido3_2.aether");
    assert_eq!(
        projeto.names(),
        ["TelaPrincipal", "Pedido", "Pedido2", "Pedido3"]
    );
    assert!(projeto.validate().is_ok());
}

#[test]
fn renomear_tela_arrasta_o_arquivo_e_a_inicial() {
    let mut projeto = AppProject::new("App");
    let novo = projeto
        .rename_screen("TelaPrincipal", "meu pedido")
        .unwrap();
    assert_eq!(novo, "MeuPedido");
    assert_eq!(projeto.file_of("MeuPedido"), Some("meu_pedido.aether"));
    // A inicial seguiu o nome: sem isso o app rodaria uma tela que não existe.
    assert_eq!(projeto.start, "MeuPedido");
    assert!(projeto.rename_screen("Inexistente", "X").is_err());
    // O mesmo nome escrito de outro jeito é não fazer nada, não apelido novo.
    assert_eq!(
        projeto.rename_screen("MeuPedido", "meu pedido").unwrap(),
        "MeuPedido"
    );
    assert_eq!(projeto.names(), ["MeuPedido"]);
}

#[test]
fn renomear_para_o_nome_de_outra_tela_e_recusado() {
    let mut projeto = AppProject::new("App");
    projeto.add_screen("Cadastro");
    assert!(projeto.rename_screen("TelaPrincipal", "Cadastro").is_err());
    assert_eq!(projeto.names(), ["TelaPrincipal", "Cadastro"]);
    // Trocar para o mesmo nome não é erro, é não fazer nada.
    assert_eq!(
        projeto.rename_screen("Cadastro", "Cadastro").unwrap(),
        "Cadastro"
    );
}

#[test]
fn a_ultima_tela_nunca_sai_do_projeto() {
    let mut projeto = AppProject::new("App");
    assert!(projeto.remove_screen("TelaPrincipal").is_err());
    assert_eq!(projeto.screens.len(), 1);
    projeto.add_screen("Cadastro");
    // Remover a inicial passa o bastão para a primeira que sobrou.
    projeto.remove_screen("TelaPrincipal").unwrap();
    assert_eq!(projeto.names(), ["Cadastro"]);
    assert_eq!(projeto.start, "Cadastro");
    assert!(projeto.remove_screen("Fantasma").is_err());
}

#[test]
fn o_projeto_valida_o_que_o_codegen_precassa() {
    let mut projeto = AppProject::new("App");
    projeto.add_screen("Cadastro");
    projeto.screens[1].file = "../fora.aether".into();
    assert!(projeto.validate().is_err());
    projeto.screens[1].file = "C:/absoluto.aether".into();
    assert!(projeto.validate().is_err());
    projeto.screens[1].file = "tela_principal.aether".into();
    assert!(projeto.validate().is_err());
    projeto.screens[1] = ScreenRef {
        name: "Cadastro".into(),
        file: "cadastro.aether".into(),
    };
    projeto.start = "Fantasma".into();
    assert!(projeto.validate().is_err());
    projeto.start = "Cadastro".into();
    assert!(projeto.validate().is_ok());
    projeto.version = 99;
    assert!(projeto.validate().is_err());
}

#[test]
fn ron_do_projeto_faz_roundtrip() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Pedido");
    let texto = projeto.to_ron().unwrap();
    let lido = AppProject::from_ron(&texto).unwrap();
    assert_eq!(lido, projeto);
    assert!(AppProject::from_ron("AppProject()").is_err());
}

#[test]
fn nome_de_tela_vira_identificador() {
    let projeto = AppProject::new("App");
    assert_eq!(projeto.next_name("meu pedido"), "MeuPedido");
    assert_eq!(projeto.next_name(""), "Tela");
    assert_eq!(projeto.next_name("2"), "Tela2");
    // Reservado do Rust não entra como nome, mesmo escrito à mão no arquivo.
    assert!(!valid_screen_name("if"));
    assert!(!valid_screen_name("2 Tela"));
    assert!(valid_screen_name("TelaPedido"));
    assert!(!valid_screen_name("tela-pedido"));
    assert!(!valid_screen_name(""));
}
#[test]
fn fonte_importa_csv_e_chuta_o_tipo_de_cada_coluna() {
    let csv =
        "cliente;itens;total;ago;pago\nAna;2;10,50;2026-01-05;sim\nBruno;3;20;2026-02-01;nao\n";
    let fonte = DataSource::from_csv("Pedido", csv).unwrap();
    let tipos: Vec<FieldType> = fonte.campos.iter().map(|c| c.tipo).collect();
    assert_eq!(
        tipos,
        vec![
            FieldType::Texto,
            FieldType::Inteiro,
            FieldType::Decimal,
            FieldType::Data,
            FieldType::Logico
        ]
    );
    assert_eq!(
        fonte.nome, "pedido",
        "o nome vira o identificador minúsculo"
    );
    assert_eq!(fonte.linhas.len(), 2);
    assert_eq!(fonte.texto(0, "cliente"), "Ana");
    assert_eq!(fonte.texto(0, "total"), "10.5");
    assert_eq!(fonte.valor(1, "pago"), Some(&DataValue::Logico(false)));
    assert_eq!(fonte.valor(0, "itens"), Some(&DataValue::Inteiro(2)));
}

#[test]
fn csv_do_exporta_volta_igual_pro_importa() {
    let mut fonte = DataSource::new("notas").with_field("texto", FieldType::Texto);
    fonte.push_bruto(&["Olá, \"mundo\""]);
    fonte.push_bruto(&["linha\nquebrada"]);
    let lido = DataSource::from_csv("notas", &fonte.para_csv()).unwrap();
    assert_eq!(lido.linhas, fonte.linhas);
}

#[test]
fn campo_vazio_da_fonte_limpa_o_que_esta_ligado() {
    let vazio = DataValue::analisar(FieldType::Inteiro, "");
    assert_eq!(vazio, DataValue::Vazio);
    assert_eq!(DataValue::Vazio.texto_exibicao(), "");
}

#[test]
fn fonte_recusa_linha_torta_e_valor_fora_do_tipo() {
    let mut fonte = DataSource::new("pedido")
        .with_field("cliente", FieldType::Texto)
        .with_field("itens", FieldType::Inteiro);
    fonte.linhas.push(vec![DataValue::texto("Ana")]);
    assert!(fonte.validate().is_err());

    fonte.linhas.clear();
    fonte
        .linhas
        .push(vec![DataValue::texto("Ana"), DataValue::Decimal(1.5)]);
    let erro = fonte.validate().unwrap_err().to_string();
    assert!(erro.contains("não cabe"), "{erro}");
}

/// O manifesto gravado antes da fase 28 não tem a chave `ttl`: precisa carregar sem
/// ela, porque um projeto que não abre é pior que um projeto sem recarga.
#[test]
fn manifesto_antigo_carrega_sem_ttl() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Pedido");
    projeto.sources.push(
        DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_origem("csv:dados/pedidos.csv"),
    );
    let texto = projeto.to_ron().unwrap();
    assert!(
        !texto.contains("ttl"),
        "fonte sem prazo não escreve a chave no manifesto: {texto}"
    );
    let lido = AppProject::from_ron(&texto).unwrap();
    assert_eq!(lido, projeto);
    let fonte = lido.fonte("pedido").unwrap();
    assert_eq!(fonte.ttl, None);
    assert_eq!(fonte.prazo(), None);
    assert!(
        !fonte.viva(),
        "fonte parada não promete recarga, mesmo com origem escrita"
    );
}

#[test]
fn o_prazo_da_fonte_vive_e_volta_do_manifesto() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Pedido");
    projeto.sources.push(
        DataSource::new("fornecedores")
            .with_field("razao", FieldType::Texto)
            .with_origem("csv:dados/fornecedores.csv")
            .with_ttl(30),
    );
    let texto = projeto.to_ron().unwrap();
    assert!(
        texto.contains("ttl"),
        "o prazo precisa ir para o arquivo: {texto}"
    );
    let lido = AppProject::from_ron(&texto).unwrap();
    let fonte = lido.fonte("fornecedores").unwrap();
    assert_eq!(fonte.prazo(), Some(30));
    assert!(fonte.viva());
}

/// Zero é «parada», e o teto existe para o `ttl: 300000` de quem contou um zero a
/// mais: sem recusa, o IDE recarregaria o conector para sempre sem ninguém ver.
#[test]
fn o_prazo_recusa_o_que_nao_e_prazo() {
    assert_eq!(DataSource::new("a").with_ttl(0).prazo(), None);
    let parada = DataSource::new("a")
        .with_field("x", FieldType::Texto)
        .with_origem("csv:x.csv")
        .with_ttl(0);
    parada.validate().unwrap();
    assert!(!parada.viva());

    let mut absurdo = DataSource::new("a")
        .with_field("x", FieldType::Texto)
        .with_origem("csv:x.csv");
    absurdo.ttl = Some(TTL_MAXIMO + 1);
    let erro = absurdo.validate().unwrap_err().to_string();
    assert!(erro.contains("acima do teto"), "{erro}");

    let mut teto = DataSource::new("a")
        .with_field("x", FieldType::Texto)
        .with_origem("csv:x.csv");
    teto.ttl = Some(TTL_MAXIMO);
    teto.validate().unwrap();
}

#[test]
fn ligacao_aponta_fonte_ou_coluna_que_nao_existem() {
    let mut projeto = AppProject::new("loja");
    projeto.sources.push(
        DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_field("itens", FieldType::Inteiro),
    );
    projeto.validate().unwrap();

    let mut doc = DesignDocument::new("Pedido");
    let bom = ComponentNode::new(ComponentType::Text)
        .with_name("Cliente")
        .com_ligacao("pedido", "cliente");
    let errado = ComponentNode::new(ComponentType::TextInput)
        .with_name("Total")
        .com_ligacao("pedido", "total");
    let some = ComponentNode::new(ComponentType::Text).with_name("Fora");
    doc.root.children = vec![bom, errado, some];
    let binds = data_binds(&doc);
    assert_eq!(binds.len(), 2, "só quem tem ligação aparece");
    let soltas = projeto.dangling_binds(&binds);
    assert_eq!(soltas.len(), 1, "só a coluna inexistente avisa");
    assert_eq!(soltas[0].component, "Total");

    projeto.sources[0].campos.push(DataField {
        nome: "total".into(),
        tipo: FieldType::Decimal,
    });
    assert!(projeto.dangling_binds(&data_binds(&doc)).is_empty());
}

#[test]
fn fonte_em_uso_conta_as_telas_que_ligam_nela() {
    let mut doc = DesignDocument::new("Pedido");
    doc.root
        .children
        .push(ComponentNode::new(ComponentType::Text).com_ligacao("pedido", "cliente"));
    let outro = DesignDocument::new("Sobre");
    let projeto = AppProject::new("loja");
    assert_eq!(
        projeto.fonte_em_uso(&[("Pedido".into(), doc), ("Sobre".into(), outro)], "pedido"),
        1
    );
}

#[test]
fn nome_de_fonte_e_livre_e_snake_case() {
    let mut projeto = AppProject::new("loja");
    assert_eq!(projeto.next_source_name("Meu Pedido"), "meu_pedido");
    projeto.sources.push(DataSource::new("meu_pedido"));
    assert_eq!(projeto.next_source_name("meu pedido"), "meu_pedido2");
}

/// Cabeçalho de planilha não é identificador de código: acento e espaço viram
/// coluna legítima, repetida ganha sufixo — senão o manifesto salvava inválido.
#[test]
fn cabecalho_torto_do_csv_vira_coluna_valida() {
    let fonte =
        DataSource::from_csv("Pedidos", "Cliente do mês;Cliente do mês\nAna;Bruno\n").unwrap();
    let nomes: Vec<String> = fonte.campos.iter().map(|c| c.nome.clone()).collect();
    assert_eq!(
        nomes,
        vec!["cliente_do_mês".to_string(), "cliente_do_mês2".to_string()],
        "{nomes:?}"
    );
    assert_eq!(fonte.nome, "pedidos");
    fonte.validate().unwrap();
}

/// O botão de cursor mora no evento: quem declara a ação declara o movimento.
#[test]
fn acao_de_cursor_anda_junto_com_a_navegacao() {
    let mut node = ComponentNode::new(ComponentType::Button).with_name("Proximo");
    node.events.push(
        EventBinding::new(node.id, "onClick", EventHandler::CallFunction("ir".into()))
            .going_to(NavTarget::to("Tela2", NavMode::Push))
            .moving_cursor(CursorAction::novo("pedido", CursorOp::Ultimo)),
    );
    let mut doc = DesignDocument::new("Pedido");
    doc.root.children.push(node);
    let lido = DesignDocument::from_ron(&doc.to_ron().unwrap()).unwrap();
    let vinculo = &lido.root.children[0].events[0];
    assert_eq!(
        vinculo.cursor,
        Some(CursorAction::novo("pedido", CursorOp::Ultimo))
    );
    assert!(
        vinculo.nav.is_some(),
        "a navegação continua no mesmo evento"
    );
}

/// Vínculo gravado antes da Fase 20 não tem a chave `cursor` — e continua lendo.
#[test]
fn vinculo_velho_de_evento_continua_lendo() {
    let texto = "(source:(7),event_name:\"onClick\",handler:CallFunction(\"ir\"))";
    let vinculo: EventBinding = ron::from_str(texto).unwrap();
    assert!(vinculo.nav.is_none());
    assert!(vinculo.cursor.is_none());
}

#[test]
fn manifesto_e_documento_velhos_sem_dados_continuam_lendo() {
    let ron = "(version:1,name:\"loja\",start:\"T\",screens:[(name:\"T\",file:\"t.aether\")])";
    let projeto = AppProject::from_ron(ron).unwrap();
    assert!(projeto.sources.is_empty());

    let doc = DesignDocument::new("SemDados");
    let texto = doc.to_ron().unwrap();
    assert!(!texto.contains("data_bind"), "{texto}");
    assert!(DesignDocument::from_ron(&texto).is_ok());
}

/// O exemplo publicado carrega com fontes, ligações e cursores coerentes.
#[test]
fn exemplo_loja_carrega_com_dados_e_cursores() {
    fn cursores(node: &ComponentNode, out: &mut usize) {
        for binding in &node.events {
            if binding.cursor.is_some() {
                *out += 1;
            }
        }
        for child in &node.children {
            cursores(child, out);
        }
    }

    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/loja");
    let manifesto = std::fs::read_to_string(raiz.join("loja.aetherproj")).unwrap();
    let projeto = AppProject::from_ron(&manifesto).unwrap();
    projeto.validate().unwrap();
    projeto.validate_sources().unwrap();
    assert_eq!(projeto.sources.len(), 3, "cardapio, pedidos e fornecedores");

    // No exemplo a origem é conector, não nota: cada arquivo apontado tem que
    // existir, senão o app gerado cai na reserva do manifesto sem ninguém ver.
    for fonte in &projeto.sources {
        let plano = fonte
            .conector()
            .unwrap_or_else(|e| panic!("{}: {e}", fonte.nome))
            .unwrap_or_else(|| panic!("{} sem conector", fonte.nome));
        if let Some(arquivo) = plano.arquivo() {
            assert!(raiz.join(arquivo).is_file(), "{arquivo} sumiu do exemplo");
        }
    }

    let mut docs = Vec::new();
    for tela in &projeto.screens {
        let corpo = std::fs::read_to_string(raiz.join(&tela.file)).unwrap();
        docs.push((tela.name.clone(), DesignDocument::from_ron(&corpo).unwrap()));
    }

    let mut fluxos: Vec<BindFlow> = Vec::new();
    let mut movimentos = 0usize;
    for (_, doc) in &docs {
        fluxos.extend(data_binds(doc));
        cursores(&doc.root, &mut movimentos);
    }
    assert!(projeto.dangling_binds(&fluxos).is_empty(), "{fluxos:?}");
    assert_eq!(
        fluxos.len(),
        6,
        "nome, quantidade, destaque, a lista de pedidos, a caixa de fornecedor e o prazo"
    );
    assert_eq!(movimentos, 4, "confirmar posta e os cursores dos botões");
}

/// Todo `.aether` gravado antes da fase do flex não tem `flex` nem `flex_grow`. Sem
/// `#[serde(default)]` esses documentos deixariam de abrir — que é justamente o que a
/// fase não pode fazer, porque o flex é opt-in e ligá-lo em silêncio reescreveria a
/// tela de quem já a desenhou.
#[test]
fn documento_antigo_abre_sem_os_campos_do_flex() {
    let antigo = "(
        x: 0.0,
        y: 0.0,
        width: Px(360.0),
        height: Px(640.0),
        min_width: Auto,
        min_height: Auto,
        max_width: Auto,
        max_height: Auto,
        margin: (top: 0.0, right: 0.0, bottom: 0.0, left: 0.0),
        padding: (top: 0.0, right: 0.0, bottom: 0.0, left: 0.0),
        flex_direction: Row,
        justify_content: Start,
        align_items: Stretch,
        gap: 0.0,
    )";
    let l: LayoutConstraints = ron::from_str(antigo).expect("documento antigo");
    assert!(
        !l.flex,
        "flex ligado em silêncio reescreveria a tela do autor"
    );
    assert_eq!(l.flex_grow, 0.0);
    // O que se grava de volta carrega os campos novos, para o arquivo não perder o flex.
    let volta = ron::to_string(&l).expect("round trip");
    let de_volta: LayoutConstraints = ron::from_str(&volta).expect("round trip");
    assert_eq!(de_volta, l);
    assert!(
        volta.contains("flex:"),
        "o campo novo sumiu ao gravar: {volta}"
    );
}

fn no(kind: ComponentType, nome: &str) -> ComponentNode {
    let mut node = ComponentNode::new(kind).with_name(nome);
    node.id = ComponentId(node.id.0);
    node
}

#[test]
fn o_nome_acessivel_tem_uma_precedencia() {
    let escrito = NomeA11y {
        escrito: Some("Buscar cliente"),
        legenda: Some("Buscar"),
        rotulo_antes: Some("Cliente"),
        dica: Some("nome"),
        nome: "Buscar1",
    };
    assert_eq!(nome_acessivel(&escrito), "Buscar cliente");
    // Sem o nome escrito, fala o que o olho lê no controle.
    let legenda = NomeA11y {
        escrito: None,
        ..escrito
    };
    assert_eq!(nome_acessivel(&legenda), "Buscar");
    // Sem legenda própria, o rótulo que vem antes no Tab, como o Windows rotula um campo.
    let emprestado = NomeA11y {
        legenda: None,
        ..legenda
    };
    assert_eq!(nome_acessivel(&emprestado), "Cliente");
    // Sem rótulo, a dica; sem dica, o nome do componente — nunca vazio.
    let dica = NomeA11y {
        rotulo_antes: None,
        ..emprestado
    };
    assert_eq!(nome_acessivel(&dica), "nome");
    let mudo = NomeA11y { dica: None, ..dica };
    assert_eq!(nome_acessivel(&mudo), "Buscar1");
    // Espaço sozinho não é nome: um rótulo em branco cai na peça seguinte.
    let branco = NomeA11y {
        escrito: Some("   "),
        ..mudo
    };
    assert_eq!(nome_acessivel(&branco), "Buscar1");
}

#[test]
fn o_documento_so_diz_o_que_o_componente_tem_de_fala() {
    let mut botao = no(ComponentType::Button, "Salvar1")
        .with_property("label", PropertyValue::String("Salvar".into()));
    botao
        .properties
        .set("caption", PropertyValue::String("NAO_E_USADA_AQUI".into()));
    assert_eq!(nome_acessivel_do_no(&botao), "Salvar");
    // Campo de edição: o texto dele é o valor, não o nome. Sem nome escrito e sem dica,
    // quem fala é o nome do componente.
    let mut campo = no(ComponentType::TextInput, "Nome1")
        .with_property("text", PropertyValue::String("Douglas".into()));
    campo
        .properties
        .set("placeholder", PropertyValue::String("seu nome".into()));
    assert_eq!(nome_acessivel_do_no(&campo), "seu nome");
    let com_nome = campo.with_accessible_name("Nome do cliente");
    assert_eq!(nome_acessivel_do_no(&com_nome), "Nome do cliente");
    // Container não tem fala própria: o que se ouve dele é o nome do componente.
    assert_eq!(
        nome_acessivel_do_no(&no(ComponentType::Container, "Painel1")),
        "Painel1"
    );
}

#[test]
fn o_documento_empresta_o_rotulo_que_vem_antes_no_tab() {
    let mut rotulo = no(ComponentType::Text, "Titulo1")
        .with_property("text", PropertyValue::String("Cliente".into()));
    rotulo.visible = true;
    let campo = no(ComponentType::TextInput, "Campo1");
    let raiz = no(ComponentType::Container, "Tela1")
        .with_child(rotulo)
        .with_child(campo);
    let nomes = nomes_acessiveis(&raiz);
    let id_do_campo = raiz.children[1].id;
    assert_eq!(
        nomes.get(&id_do_campo).map(String::as_str),
        Some("Cliente"),
        "o campo de edição sem fala própria leva o nome do rótulo que o antecede"
    );
}

#[test]
fn a_ordem_do_tab_e_a_pintura_sem_quem_nao_recebe_foco() {
    let inside = no(ComponentType::Slider, "Volume1");
    let caixa = no(ComponentType::Container, "Caixa1").with_child(inside);
    let invisivel = {
        let mut n = no(ComponentType::Switch, "Ligado1");
        n.visible = false;
        n
    };
    let raiz = no(ComponentType::Container, "Tela1")
        .with_child(no(ComponentType::Text, "Titulo1"))
        .with_child(no(ComponentType::Button, "Salvar1"))
        .with_child(invisivel)
        .with_child(caixa)
        .with_child(no(ComponentType::TextInput, "Campo1"));
    let ordem = ordem_de_tab(&raiz);
    let esperada = vec![
        raiz.children[1].id,             // o botão, depois do texto que não recebe foco
        raiz.children[3].children[0].id, // o slider dentro da caixa
        raiz.children[4].id,             // o campo
    ];
    assert_eq!(
        ordem, esperada,
        "pré-ordem, pulando texto, container e invisível"
    );
}

fn com_ordem(mut node: ComponentNode, ordem: i32) -> ComponentNode {
    node.layout.tab_order = Some(ordem);
    node
}

fn nomes_da_ordem(raiz: &ComponentNode) -> Vec<String> {
    ordem_de_tab(raiz)
        .iter()
        .filter_map(|id| raiz.find(*id))
        .map(|n| n.name.clone().unwrap_or_default())
        .collect()
}

#[test]
fn o_tab_order_autoral_muda_a_casa_entre_irmaos() {
    let raiz = no(ComponentType::Container, "Tela1")
        .with_child(no(ComponentType::Button, "Salvar"))
        .with_child(no(ComponentType::TextInput, "Cliente_campo"))
        .with_child(com_ordem(no(ComponentType::Button, "Cancelar"), 0));
    // "Cancelar" foi desenhado por último e escreveu a casa zero: passa na frente de quem
    // estava lá por acaso, como no Delphi quando se mexe no TabOrder da Object Inspector.
    assert_eq!(
        nomes_da_ordem(&raiz),
        vec!["Cancelar", "Salvar", "Cliente_campo"]
    );
    let alvo = raiz.children[2].id;
    assert_eq!(
        casa_na_tela(&raiz, raiz.find(alvo).unwrap()),
        Some(1),
        "a prancheta numera pela casa escrita, não pela de pintura"
    );
}

#[test]
fn o_tab_order_para_dentro_da_caixa_como_no_delphi() {
    let dentro = no(ComponentType::Container, "Caixa")
        .with_child(no(ComponentType::Button, "Sim"))
        .with_child(com_ordem(no(ComponentType::Button, "Nao"), 0))
        .with_child(com_ordem(no(ComponentType::Button, "Talvez"), 1));
    let raiz = no(ComponentType::Container, "Tela1")
        .with_child(com_ordem(no(ComponentType::Button, "Fechar"), 9))
        .with_child(dentro);
    // O número é a casa entre irmãos, e o container atravessa com os filhos dele: "Fechar" foi
    // para o fim da tela (9 contra a casa 1 da caixa), e dentro da caixa os três se reordenam
    // sozinhos — o número de fora não manda nos de dentro.
    assert_eq!(
        nomes_da_ordem(&raiz),
        vec!["Nao", "Sim", "Talvez", "Fechar"]
    );
}

#[test]
fn tab_order_repetido_e_deterministico() {
    let raiz = no(ComponentType::Container, "Tela1")
        .with_child(com_ordem(no(ComponentType::Button, "Primeiro"), 3))
        .with_child(com_ordem(no(ComponentType::Button, "Segundo"), 3));
    assert_eq!(
        nomes_da_ordem(&raiz),
        vec!["Primeiro", "Segundo"],
        "número igual não inverte a tela: desempata pela pintura"
    );
    let espelhado = no(ComponentType::Container, "Tela1")
        .with_child(com_ordem(no(ComponentType::Button, "Segundo"), 3))
        .with_child(com_ordem(no(ComponentType::Button, "Primeiro"), 3));
    assert_eq!(
        nomes_da_ordem(&espelhado),
        vec!["Segundo", "Primeiro"],
        "a mesma escrita em ordem de pintura inversa visita em ordem de pintura inversa"
    );
}

#[test]
fn o_autor_passa_na_frente_de_quem_soa_estava_na_casa() {
    // Casa 0 escrita contra a casa 0 automática do primeiro filho.
    assert_eq!(
        ordem_por_tab_order(&[None, Some(0)]),
        vec![1, 0],
        "quem escreveu o número pediu aquela casa"
    );
    assert_eq!(
        ordem_por_tab_order(&[None, None, None]),
        vec![0, 1, 2],
        "sem nenhum número escrito, a ordem é a de pintura"
    );
    assert_eq!(
        ordem_por_tab_order(&[None, Some(7), None]),
        vec![0, 2, 1],
        "número maior que o número de irmãos vai para o fim"
    );
}

#[test]
fn o_rotulo_empresta_a_fala_na_ordem_escrita() {
    let mut raiz = no(ComponentType::Container, "Tela1")
        .with_child(no(ComponentType::TextInput, "Campo1"))
        .with_child(
            no(ComponentType::Text, "Titulo1")
                .with_property("text", PropertyValue::String("Cliente".into())),
        );
    // Desenhado depois do campo, o rótulo não empresta nada: quem não vê a tela ouve o nome
    // interno, e é exatamente o aviso que a auditoria dá.
    assert_eq!(
        nomes_acessiveis(&raiz)
            .get(&raiz.children[0].id)
            .map(String::as_str),
        Some("Campo1")
    );
    // O autor escreveu TabOrder 0 no rótulo — ele passa a vir antes no Tab, e passa a emprestar.
    raiz.children[1].layout.tab_order = Some(0);
    assert_eq!(
        nomes_acessiveis(&raiz)
            .get(&raiz.children[0].id)
            .map(String::as_str),
        Some("Cliente"),
        "a fala emprestada acompanha a ordem escrita, não a de pintura"
    );
}

#[test]
fn o_tab_order_nao_suja_o_documento_de_quem_nao_escreveu() {
    let mut doc = DesignDocument::new("Pedido");
    doc.root.children.push(no(ComponentType::Button, "Salvar"));
    let gravado = doc.to_ron().unwrap();
    assert!(
        !gravado.contains("tab_order"),
        "documento intocado continua byte a byte o mesmo: {gravado}"
    );
    doc.root.children[0].layout.tab_order = Some(2);
    let recarregado = DesignDocument::from_ron(&doc.to_ron().unwrap()).unwrap();
    assert_eq!(recarregado.root.children[0].layout.tab_order, Some(2));
}

#[test]
fn a_auditoria_ava_o_tab_order_repetido_na_caixa() {
    let mut doc = DesignDocument::new("Pedido");
    doc.root.name = Some("Tela1".into());
    doc.root
        .children
        .push(com_ordem(no(ComponentType::Button, "Salvar"), 1));
    doc.root
        .children
        .push(com_ordem(no(ComponentType::Button, "Cancelar"), 1));
    let rel = crate::auditoria::auditar(&doc);
    let achado = rel
        .achados
        .iter()
        .find(|a| a.codigo == "tab-order-duplicado")
        .expect("dois irmãos com o mesmo número têm de ser ditos");
    assert_eq!(achado.componente, "Tela1");
    assert!(
        achado.descricao.contains("Cancelar") && achado.descricao.contains("Salvar"),
        "{}",
        achado.descricao
    );
    // Numerados um a um, o mesmo par não tem nada a dizer.
    doc.root.children[1].layout.tab_order = Some(2);
    assert!(
        !crate::auditoria::auditar(&doc)
            .achados
            .iter()
            .any(|a| a.codigo == "tab-order-duplicado")
    );
}

#[test]
fn cada_tipo_tem_papel_e_a_voz_dele() {
    assert_eq!(
        papel_acessivel(&ComponentType::Button),
        AccessibleRole::Button
    );
    assert_eq!(
        papel_acessivel(&ComponentType::ComboBox),
        AccessibleRole::ComboBox
    );
    assert_eq!(
        papel_acessivel(&ComponentType::ListView),
        AccessibleRole::ListBox
    );
    // Container não anuncia: a fala não enche de "grupo" a cada caixa do desenho.
    assert_eq!(
        papel_acessivel(&ComponentType::Container),
        AccessibleRole::Generic
    );
    assert_eq!(AccessibleRole::CheckBox.rotulo(), "caixa de seleção");
    assert_eq!(AccessibleRole::Generic.rotulo(), "");
}

#[test]
fn documento_antigo_abre_sem_nome_acessivel() {
    // O `.aether` de antes da acessibilidade não tem a chave: tem de abrir, e o IDE não
    // pode inventar nome para quem nunca pediu — gravar de volta continua igual.
    let antigo = "(
        id: ComponentId(2),
        name: Some(\"Salvar\"),
        component_type: Button,
        properties: (entries:{\"label\":String(\"Salvar\")}),
        layout: (
            x: 8.0, y: 8.0, width: Px(120.0), height: Px(40.0),
            min_width: Auto, min_height: Auto, max_width: Auto, max_height: Auto,
            margin: (top: 0.0, right: 0.0, bottom: 0.0, left: 0.0),
            padding: (top: 0.0, right: 0.0, bottom: 0.0, left: 0.0),
            flex: false, flex_direction: Row, justify_content: Start,
            align_items: Stretch, gap: 0.0, flex_grow: 0.0,
        ),
        children: [],
        events: [],
        visible: true,
    )";
    let node: ComponentNode = ron::from_str(antigo).expect("componente antigo");
    assert_eq!(node.accessible_name, None);
    let doc = DesignDocument::new("T").with_root(
        ComponentNode::new(ComponentType::Container)
            .with_name("Tela")
            .with_child(node),
    );
    let gravado = doc.to_ron().unwrap();
    assert!(
        !gravado.contains("accessible_name"),
        "nome acessível vazio entrou no arquivo: {gravado}"
    );
    let de_volta = DesignDocument::from_ron(&gravado).unwrap();
    assert_eq!(de_volta.to_ron().unwrap(), gravado, "gravar não é estável");
}

/// A tela do inspetor: rótulo, campo, botão e uma caixa apagada — o bastante para as
/// respostas que o autor vê enquanto edita.
fn tela_de_edicao() -> (DesignDocument, ComponentId, ComponentId) {
    let mut rotulo = no(ComponentType::Text, "Cliente_rotulo");
    rotulo
        .properties
        .set("text", PropertyValue::String("Cliente".into()));
    let mut campo = no(ComponentType::TextInput, "Cliente");
    campo.properties.set(
        "placeholder",
        PropertyValue::String("nome do cliente".into()),
    );
    let mut salvar = no(ComponentType::Button, "SalvarBtn");
    salvar
        .properties
        .set("text", PropertyValue::String("Salvar".into()));
    let mut excluir = no(ComponentType::Button, "ExcluirBtn");
    excluir
        .properties
        .set("text", PropertyValue::String("Excluir".into()));
    excluir
        .properties
        .set("enabled", PropertyValue::Boolean(false));
    let (campo_id, salvar_id) = (campo.id, salvar.id);
    let raiz = ComponentNode::new(ComponentType::Container)
        .with_name("Forma")
        .with_child(rotulo)
        .with_child(campo)
        .with_child(salvar)
        .with_child(excluir);
    (
        DesignDocument::new("T").with_root(raiz),
        campo_id,
        salvar_id,
    )
}

#[test]
fn cada_papel_tem_um_equivalente_na_plataforma() {
    assert_eq!(
        papel_da_plataforma(AccessibleRole::Button),
        accesskit::Role::Button
    );
    assert_eq!(
        papel_da_plataforma(AccessibleRole::LabelText),
        accesskit::Role::Label
    );
    assert_eq!(
        papel_da_plataforma(AccessibleRole::ProgressBar),
        accesskit::Role::ProgressIndicator
    );
    assert_eq!(
        papel_da_plataforma(AccessibleRole::Generic),
        accesskit::Role::GenericContainer
    );
    assert_eq!(
        papel_da_plataforma(AccessibleRole::MultilineTextInput),
        accesskit::Role::MultilineTextInput
    );
}

/// O rascunho do inspetor ainda não voltou para o documento: as duas funções abaixo falam a
/// verdade da tela em edição, com os vizinhos reais.
#[test]
fn o_rascunho_do_inspetor_responde_a_fala_e_a_casa_no_tab() {
    let (doc, campo_id, salvar_id) = tela_de_edicao();
    let raiz = &doc.root;
    let mut campo = raiz.find(campo_id).unwrap().clone();
    let mut salvar = raiz.find(salvar_id).unwrap().clone();

    // O campo sem nome escrito rouba o rótulo de antes; escrito, é ele quem manda.
    assert_eq!(nome_na_tela(raiz, &campo), "Cliente");
    campo.accessible_name = Some("Nome do cliente".into());
    assert_eq!(nome_na_tela(raiz, &campo), "Nome do cliente");
    // E a fala segue o que se edita na hora: sem o texto gravado no documento.
    salvar
        .properties
        .set("text", PropertyValue::String("Gravar".into()));
    assert_eq!(nome_na_tela(raiz, &salvar), "Gravar");

    // Casas: o campo é 1, o botão 2; o invisível e o apagado não têm casa.
    assert_eq!(casa_na_tela(raiz, &campo), Some(1));
    assert_eq!(casa_na_tela(raiz, &salvar), Some(2));
    let mut lista = no(ComponentType::ListView, "Clientes");
    assert_eq!(casa_na_tela(raiz, &lista), None, "fora da tela não há casa");
    // Um nó que troca de tipo entra ou sai da contagem conforme o rascunho.
    campo.component_type = ComponentType::Container;
    assert_eq!(casa_na_tela(raiz, &campo), None);
    lista.component_type = ComponentType::Button;
    lista.visible = false;
    assert_eq!(casa_na_tela(raiz, &lista), None);
}

/// A operação de escrita mora no manifesto como texto, igual à origem: um campo que o autor
/// lê, edita e o IDE mostra sem formulário nenhum no meio.
#[test]
fn a_operacao_vai_para_o_manifesto_e_volta_igual() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Pedido");
    projeto.sources.push(
        DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_origem("https://api.acme.test/v1/pedidos")
            .with_escrita("PUT https://api.acme.test/v1/pedidos/{cliente}"),
    );
    projeto.validate().unwrap();
    let texto = projeto.to_ron().unwrap();
    assert!(
        texto.contains("PUT https://api.acme.test/v1/pedidos/{cliente}"),
        "o manifesto guarda o que o autor escreveu: {texto}"
    );
    let lido = AppProject::from_ron(&texto).unwrap();
    assert_eq!(lido, projeto);
    let operacao = lido
        .fonte("pedido")
        .unwrap()
        .operacao()
        .unwrap()
        .expect("operação lida de volta");
    assert_eq!(operacao.verbo, Verbo::Put);
    assert_eq!(operacao.marcadores(), ["cliente"]);
}

#[test]
fn a_fonte_sem_operacao_nao_escreve_a_chave() {
    let mut projeto = AppProject::new("Loja");
    projeto.add_screen("Pedido");
    projeto.sources.push(
        DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_origem("https://api.acme.test/v1/pedidos"),
    );
    let texto = projeto.to_ron().unwrap();
    assert!(
        !texto.contains("escrita"),
        "fonte só de leitura continua byte a byte a mesma: {texto}"
    );
    let fonte = AppProject::from_ron(&texto).unwrap();
    let fonte = fonte.fonte("pedido").unwrap();
    assert_eq!(fonte.escrita, None);
    assert_eq!(fonte.operacao().unwrap(), None);
    assert!(
        DataSource::new("p").with_escrita("   ").escrita.is_none(),
        "espaço no campo é fonte sem escrita"
    );
}

#[test]
fn a_operacao_sozinha_nao_valida() {
    for origem in [
        None,
        Some("csv:dados/pedidos.csv"),
        Some("sqlite:loja.db#pedidos"),
        Some("odbc:DSN=Loja"),
    ] {
        let mut fonte = DataSource::new("pedido")
            .with_field("cliente", FieldType::Texto)
            .with_escrita("PUT https://api.acme.test/pedidos/{cliente}");
        fonte.origem = origem.map(str::to_string);
        let erro = fonte.validate().unwrap_err().to_string();
        assert!(
            erro.contains("não tem onde escrever"),
            "{origem:?} → {erro}"
        );
    }

    let torta = DataSource::new("pedido")
        .with_field("cliente", FieldType::Texto)
        .with_origem("https://api.acme.test/pedidos")
        .with_escrita("GET https://api.acme.test/pedidos");
    let erro = torta.validate().unwrap_err().to_string();
    assert!(erro.contains("não escreve nada"), "{erro}");
}

#[test]
fn a_operacao_pede_coluna_que_a_fonte_nao_tem() {
    let mut fonte = DataSource::new("pedido")
        .with_field("cliente", FieldType::Texto)
        .with_origem("https://api.acme.test/pedidos")
        .with_escrita("PUT https://api.acme.test/pedidos/{id}");
    let erro = fonte.validate().unwrap_err().to_string();
    assert!(erro.contains("pede {id}"), "{erro}");

    fonte.escrita = Some("PUT https://api.acme.test/pedidos/{cliente}".into());
    fonte.validate().unwrap();
}

#[test]
fn o_registro_do_cursor_so_tem_as_colunas_da_fonte() {
    let mut fonte = DataSource::new("pedido")
        .with_field("cliente", FieldType::Texto)
        .with_field("itens", FieldType::Inteiro);
    fonte
        .linhas
        .push(vec![DataValue::texto("Ana"), DataValue::Inteiro(2)]);
    fonte.linhas.push(vec![DataValue::texto("Bia")]);
    assert_eq!(
        fonte.registro(0),
        vec![
            ("cliente".to_string(), DataValue::texto("Ana")),
            ("itens".to_string(), DataValue::Inteiro(2)),
        ]
    );
    assert_eq!(
        fonte.registro(1)[1].1,
        DataValue::Vazio,
        "linha curta não empresta valor de outra"
    );
    assert!(
        fonte.registro(9).is_empty(),
        "cursor fora da faixa não inventa registro"
    );
}

#[test]
fn o_valor_da_fonte_vira_json_do_seu_tipo() {
    assert_eq!(
        DataValue::texto("Ana").para_json(),
        ValorJson::Texto("Ana".into())
    );
    assert_eq!(DataValue::Inteiro(7).para_json(), ValorJson::Inteiro(7));
    assert_eq!(DataValue::Decimal(1.5).para_json(), ValorJson::Numero(1.5));
    assert_eq!(
        DataValue::logico(true).para_json(),
        ValorJson::Booleano(true)
    );
    assert_eq!(
        DataValue::Data("2026-12-23".into()).para_json(),
        ValorJson::Texto("2026-12-23".into())
    );
    assert_eq!(
        DataValue::texto("  Ana  ").para_json(),
        ValorJson::Texto("  Ana  ".into()),
        "o corpo manda o texto como ele está na célula"
    );
    assert_eq!(DataValue::Vazio.para_json(), ValorJson::Ausente);
    assert_eq!(
        DataValue::Decimal(f64::NAN).para_json(),
        ValorJson::Ausente,
        "número que não é número não apaga a coluna"
    );
}

#[test]
fn so_o_que_identifica_a_linha_vai_para_o_caminho() {
    assert_eq!(DataValue::inteiro(42).no_caminho().as_deref(), Some("42"));
    assert_eq!(
        DataValue::logico(false).no_caminho().as_deref(),
        Some("false")
    );
    assert_eq!(DataValue::Decimal(1.5).no_caminho().as_deref(), Some("1.5"));
    assert_eq!(
        DataValue::texto("  Ana  ").no_caminho().as_deref(),
        Some("Ana"),
        "o caminho aparas as beiras, que não identificam ninguém"
    );
    for mudo in [
        DataValue::Vazio,
        DataValue::texto("   "),
        DataValue::Decimal(f64::NAN),
    ] {
        assert_eq!(mudo.no_caminho(), None, "{mudo:?} não identifica linha");
    }
}
