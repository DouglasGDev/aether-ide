# Câmera e recursos do celular

O seu código **pede** e o celular faz. Quando há o que devolver, como uma foto ou a localização, a resposta vai para o componente que você indicar, e o **Alteração** dele (`onChange`) é chamado.

Na aba **Eventos**, os botões de **Inserir no código** escrevem essas linhas para você.

## Tirar uma foto

Ponha um **Imagem** na tela, chame-o de `Foto`, e no clique de um botão:

```rust
app.tirar_foto("Foto");
```

A câmera do aparelho abre. Ao confirmar, a foto aparece no `Foto`. Para fazer algo nesse momento, dê um duplo clique no Imagem e escreva o código:

```rust
pub fn foto_on_change(app: &mut App) {
    if let Some(arquivo) = app.foto("Foto") {
        app.message(&format!("Foto guardada em {arquivo}"));
    }
}
```

A foto fica dentro do app, já do lado certo e reduzida para caber na memória. Ela não vai para a galeria, e desinstalar o app a apaga. Para escolher uma foto que já está no aparelho, troque por `app.escolher_foto("Foto")`.

`app.mostrar_foto("Foto", arquivo)` mostra um PNG ou JPEG que você já tem, e com o texto vazio tira a foto da tela.

## Onde o aparelho está

Ponha um **Texto** chamado `Onde` e chame:

```rust
app.pedir_localizacao("Onde");
```

Na primeira vez o Android pergunta se o app pode. Com o sim, o `Onde` recebe a latitude e a longitude, e o `onChange` dele é chamado. Os números também ficam disponíveis:

```rust
if let Some((latitude, longitude)) = app.localizacao() {
    app.message(&format!("Você está em {latitude:.3}, {longitude:.3}"));
}
```

## Vibrar, compartilhar e abrir

```rust
app.vibrar(200); // milissegundos
app.compartilhar("Olha o que eu fiz");
app.abrir_link("https://douglasgdev.github.io/aether-ide/");
app.abrir_link("tel:190");
app.abrir_link("mailto:alguem@exemplo.com");
```

## Permissões

O APK só pede o que o seu código usa. A localização entra quando há um `pedir_localizacao` em algum arquivo do app, e a vibração quando há um `vibrar`. A câmera não precisa de permissão, porque quem fotografa é o app de câmera do aparelho.

Se a pessoa negar, o app avisa no rodapé e continua funcionando. Para liberar depois: **Configurações → Apps →** o seu app **→ Permissões**.

## Onde funciona

- **No APK:** tudo desta página.
- **No computador (F5):** só o `abrir_link` para endereços `http`. O resto mostra um aviso de que é do celular.
- **No espelho (Ver no celular):** o seu código Rust não roda ali, então nada disso acontece.

Ainda não há notificações, sensores, áudio nem vídeo.
