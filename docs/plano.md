# Plano do Aether

O que já funciona e o que ainda falta. Situação em 27/12/2026, versão 0.1.3.

## Feito

**Desenhar**
- [x] Arrastar componentes, ajustar propriedades, desfazer, copiar e colar
- [x] Âncoras, layout flexível, abas e várias telas com navegação
- [x] Temas, estilos prontos e modo escuro
- [x] Componentes próprios, guardados a partir de uma seleção

**Programar**
- [x] Eventos em Rust num `handlers.rs` que é seu e nunca é reescrito
- [x] Inserir código por componente, lista de ações e erros clicáveis
- [x] Rodar de dentro da IDE (F5) e conferir cada ação sem abrir o app (F6)
- [x] Bibliotecas do crates.io no app gerado
- [x] Ajuda dentro da IDE (F1)

**Dados**
- [x] CSV, SQLite, ODBC (Windows) e REST, com leitura e gravação

**Celular**
- [x] Prévia ao vivo por QR code
- [x] APK gerado pela IDE, com ícone próprio, e instalação pelo cabo
- [x] Toque, gestos (rolagem com impulso, toque longo, deslizar) e teclado
- [x] Câmera, galeria, localização, vibração, compartilhar e abrir link

**Trabalhar com um assistente**
- [x] `aether-ide --mcp`: um assistente cria o app, desenha as telas, confere e gera o código
- [x] O assistente escreve a lógica (`handlers.rs`) uma função por vez
- [x] A IDE encaixada na janela de outro programa, gravando sozinha e seguindo o assistente
- [x] A tela aberta acompanha o arquivo quando outra mão o muda, sem perder o que está em edição
- [x] Um arquivo de tela que não abre fica como está, em vez de virar uma tela em branco

**Distribuição**
- [x] [Versão para Windows](https://github.com/DouglasGDev/aether-ide/releases/latest), licença MIT ou Apache 2.0 e avisos de terceiros
- [x] Modelo para baixar e customizar: [Aurora Café](modelos/aurora-cafe.zip)
- [x] Exemplos: [Aurora Café](../examples/cafe), [vitrine](../examples/vitrine) e [loja](../examples/loja)

## Falta

**Próximos passos**
- [ ] Acentos no teclado do Android, e a tela subir quando o teclado cobre o campo
- [ ] Notificações e sensores
- [ ] Banco de dados e internet dentro do APK (hoje só vão as linhas escritas no projeto)
- [ ] APK para publicar na Play Store (chave própria e formato AAB)

**Depois**
- [ ] Tema escuro na IDE, para combinar com o programa em que ela se encaixa
- [ ] iOS (precisa de um Mac para compilar)
- [ ] Controles que se desenham sozinhos, como gráficos
- [ ] Áudio e vídeo
- [ ] A prévia no celular executar o código Rust (hoje mostra desenho e navegação)

**Acabamento**
- [ ] Escolher um modelo de dentro da IDE (Arquivo → Novo a partir de um modelo)
- [ ] Janela de escolher arquivo no "Abrir" (hoje o caminho é digitado)
- [ ] Abrir a IDE sem a janela preta junto, e assinar o programa para o Windows não avisar
- [ ] Testar a instalação num computador que nunca teve Rust
- [ ] Testar em Linux e macOS
- [ ] Interface também em inglês
- [ ] Vídeo curto de demonstração

Ideias e correções são bem-vindas: veja o [guia para contribuir](../CONTRIBUTING.md).
