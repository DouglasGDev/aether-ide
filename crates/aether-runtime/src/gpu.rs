//! Janela desktop da tela gerada: winit para janela e input, wgpu para os
//! quads (retângulos, círculos, triângulos, bordas) e glyphon/cosmic-text para texto.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aether_core::Color;
use glyphon::{
    Attrs, Buffer, Cache, Color as GlyphColor, ColorMode, Family, FontSystem, Metrics, Resolution,
    Shaping, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight,
};
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Size};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::imagem::PintorDeImagens;
use crate::toque::{Dedo, Lado, Tocavel};
use crate::{
    app::{App, ScreenFn, seed_state},
    interact::{self, Fired, Interaction},
    layout::{RectF, flatten},
    router::Router,
    scene::{self, Scene, Shape},
    vivo::{Despertar, Vivas},
    widget::Widget,
};

const QUAD_SHADER: &str = r#"
struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) qmeta: vec4<f32>,
    @location(3) fill: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) clip_rect: vec4<f32>,
    @location(6) shadow: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) corner: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) viewport: vec4<f32>,
    @location(3) qmeta: vec4<f32>,
    @location(4) fill: vec4<f32>,
    @location(5) border_color: vec4<f32>,
    @location(6) clip_rect: vec4<f32>,
    @location(7) shadow: vec4<f32>,
) -> VertexOut {
    var out: VertexOut;
    let point = rect.xy + corner * rect.zw;
    out.local = (corner - vec2<f32>(0.5)) * rect.zw;
    out.half_size = rect.zw * 0.5;
    out.qmeta = qmeta;
    out.fill = fill;
    out.border_color = border_color;
    out.clip_rect = clip_rect;
    out.shadow = shadow;
    out.clip_pos = vec4<f32>(
        point.x / viewport.x * 2.0 - 1.0,
        1.0 - point.y / viewport.y * 2.0,
        0.0,
        1.0,
    );
    return out;
}

fn triangle_sdf(p: vec2<f32>) -> f32 {
    let d_top = -(p.y + 1.0);
    let d_left = -dot(p - vec2<f32>(-1.0, -1.0), vec2<f32>(2.0, -1.0)) * 0.4472136;
    let d_right = -dot(p - vec2<f32>(1.0, -1.0), vec2<f32>(-2.0, -1.0)) * 0.4472136;
    return max(max(d_top, d_left), d_right);
}

fn shape_sdf(p: vec2<f32>, half: vec2<f32>, qmeta: vec4<f32>) -> f32 {
    if (qmeta.z < 0.5) {
        let r = min(qmeta.x, min(half.x, half.y));
        let q = abs(p) - (half - vec2<f32>(r));
        // O `min` dá a distância por dentro: sem ele o miolo de um canto reto vale 0, que
        // o serrilhado pinta a 50% (e a borda, se houver, cobre a caixa inteira).
        return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    }
    if (qmeta.z < 1.5) {
        return length(p) - min(half.x, half.y);
    }
    var t = p / half;
    if (qmeta.z > 2.5) {
        t.y = -t.y;
    }
    return triangle_sdf(t) * min(half.x, half.y);
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    // Recorte do ScrollView: `clip_rect.z == 0` significa tela inteira.
    if (input.clip_rect.z > 0.0) {
        let p = input.clip_pos.xy;
        if (p.x < input.clip_rect.x || p.x >= input.clip_rect.x + input.clip_rect.z
            || p.y < input.clip_rect.y || p.y >= input.clip_rect.y + input.clip_rect.w) {
            discard;
        }
    }
    let sh = input.shadow;
    var half = input.half_size;
    // A geometria é alargada pela sombra na CPU; o SDF volta ao tamanho real.
    if (sh.w > 0.0) {
        half = half - vec2<f32>(sh.z + abs(sh.x), sh.z + abs(sh.y));
    }
    half = max(half, vec2<f32>(0.5));
    let d = shape_sdf(input.local, half, input.qmeta);
    let fill = 1.0 - smoothstep(-0.5, 0.5, d);
    var rgb = input.fill.rgb;
    var alpha = fill * input.fill.a;
    if (input.qmeta.y > 0.0) {
        let inner = smoothstep(-input.qmeta.y - 0.5, -input.qmeta.y + 0.5, d);
        let ring = fill * inner;
        rgb = mix(input.border_color.rgb, input.fill.rgb, 1.0 - ring);
        alpha = fill * mix(input.border_color.a, input.fill.a, 1.0 - ring);
    }
    let premul = rgb * alpha;
    if (sh.w > 0.0) {
        let sd = shape_sdf(input.local - sh.xy, half, input.qmeta);
        let blur = max(sh.z, 0.75);
        let sa = clamp(1.0 - smoothstep(-blur * 0.5, blur * 0.5, sd), 0.0, 1.0) * sh.w;
        // Sombra preta: só o alpha compõe, escurecendo o que já está no framebuffer.
        alpha = alpha + sa * (1.0 - alpha);
    }
    return vec4<f32>(premul, alpha);
}
"#;

/// Dados por instância do quad (112 bytes): rect alargado pela sombra, viewport,
/// meta, fill, borda, recorte e sombra — tudo em pixels.
fn quad_instance(
    quad: &scene::Quad,
    clip: Option<RectF>,
    scale: f32,
    viewport: [f32; 4],
    out: &mut Vec<f32>,
) {
    let mode = match quad.shape {
        Shape::Rect => 0.0,
        Shape::Circle => 1.0,
        Shape::TriangleDown => 2.0,
        Shape::TriangleUp => 3.0,
    };
    let (sx, sy, blur, sa) = (
        quad.shadow[0] * scale,
        quad.shadow[1] * scale,
        quad.shadow[2] * scale,
        quad.shadow[3],
    );
    let (pad_x, pad_y) = if sa > 0.0 {
        (blur + sx.abs(), blur + sy.abs())
    } else {
        (0.0, 0.0)
    };
    out.extend_from_slice(&[
        quad.rect.x * scale - pad_x,
        quad.rect.y * scale - pad_y,
        quad.rect.width * scale + pad_x * 2.0,
        quad.rect.height * scale + pad_y * 2.0,
        viewport[0],
        viewport[1],
        0.0,
        0.0,
        quad.radius * scale,
        quad.border_width * scale,
        mode,
        0.0,
    ]);
    out.extend_from_slice(&quad.fill);
    out.extend_from_slice(&quad.border);
    out.extend_from_slice(&clip.map_or([0.0; 4], |rect| {
        [
            rect.x * scale,
            rect.y * scale,
            rect.width * scale,
            rect.height * scale,
        ]
    }));
    out.extend_from_slice(&[sx, sy, blur, sa]);
}

/// Flutuantes por instância — precisa bater com o layout do pipeline.
const INSTANCE_FLOATS: usize = 28;

/// O formato que a superfície pede e a vista em que o app pinta, sempre sem `Srgb`.
///
/// As cores do documento já são sRGB e é assim que o designer (egui) as escreve. Num
/// alvo `*Srgb` a GPU toma o que o shader devolve por linear e codifica outra vez:
/// `#2563EB` chegava à tela como `#6AA7F6`. Sem essa codificação, sombra, transparência
/// e serrilhado também misturam em sRGB. Se a superfície só oferece `*Srgb`, pinta-se
/// por uma vista sem codificação.
fn formatos_da_superficie(
    oferecidos: &[wgpu::TextureFormat],
) -> (wgpu::TextureFormat, wgpu::TextureFormat) {
    let superficie = oferecidos
        .iter()
        .copied()
        // Só os de 8 bits: um `Rgba16Float` também não é `Srgb`, mas é lido como linear.
        .find(|formato| {
            matches!(
                formato,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            )
        })
        .unwrap_or(oferecidos[0]);
    (superficie, superficie.remove_srgb_suffix())
}

/// Fundo da janela: o do container raiz, com o CANVAS por baixo quando ele é
/// transparente (ScrollView como raiz, por exemplo). Sai em sRGB, como o alvo guarda.
fn cor_de_limpeza(fundo: Color) -> wgpu::Color {
    let alpha = fundo.a.clamp(0.0, 1.0);
    let canal = |frente: f32, atras: f32| f64::from(frente * alpha + atras * (1.0 - alpha));
    wgpu::Color {
        r: canal(fundo.r, scene::CANVAS[0]),
        g: canal(fundo.g, scene::CANVAS[1]),
        b: canal(fundo.b, scene::CANVAS[2]),
        a: 1.0,
    }
}

/// Atlas do texto no mesmo espaço de cor dos quads. `Web` entrega o sRGB como está; o
/// padrão converte para linear e, num alvo sem codificação, a letra sairia escura.
fn atlas_de_texto(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cache: &Cache,
    formato: wgpu::TextureFormat,
) -> TextAtlas {
    TextAtlas::with_color_mode(device, queue, cache, formato, ColorMode::Web)
}

/// O pipeline que desenha as instâncias de [`quad_instance`] num alvo em `formato`.
fn pipeline_dos_quads(device: &wgpu::Device, formato: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("quad pipeline layout"),
        bind_group_layouts: &[],
        immediate_size: 0,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("quad shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(QUAD_SHADER)),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("quad pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 0,
                        shader_location: 0,
                    }],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: (INSTANCE_FLOATS * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 0,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 16,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 32,
                            shader_location: 3,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 48,
                            shader_location: 4,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 64,
                            shader_location: 5,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 80,
                            shader_location: 6,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 96,
                            shader_location: 7,
                        },
                    ],
                }),
            ],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: formato,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Os quatro cantos e os dois triângulos que cada instância de quad repete.
fn malha_do_quad(device: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer) {
    let corner_bytes: Vec<u8> = [0.0f32, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let index_bytes: Vec<u8> = [0u16, 1, 2, 0, 2, 3]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("quad corners"),
        contents: &corner_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("quad indices"),
        contents: &index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });
    (corners, indices)
}

/// Desenha todas as instâncias num único draw.
fn pintar_quads(
    device: &wgpu::Device,
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    corners: &wgpu::Buffer,
    indices: &wgpu::Buffer,
    instances: &[f32],
) {
    let count = instances.len() / INSTANCE_FLOATS;
    if count == 0 {
        return;
    }
    let bytes: Vec<u8> = instances
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("quad instances"),
        contents: &bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    pass.set_pipeline(pipeline);
    pass.set_vertex_buffer(0, corners.slice(..));
    pass.set_vertex_buffer(1, buffer.slice(..));
    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
    pass.draw_indexed(0..6, 0, 0..count as u32);
}

struct TextCache {
    signature: (String, f32, bool, u16, u32, (u32, u32)),
    buffer: Buffer,
}

struct Gpu {
    // O Instance precisa sobreviver ao Surface e o Cache ao atlas/viewport;
    // ficam guardados só para controlar a ordem de drop.
    #[allow(dead_code)]
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    /// A vista em que se pinta: pode não ser o formato da superfície.
    formato: wgpu::TextureFormat,
    #[allow(dead_code)]
    cache: Cache,
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    quad_pipeline: wgpu::RenderPipeline,
    imagens: PintorDeImagens,
    corner_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
}

fn widgets_of(root: &Widget) -> Vec<&Widget> {
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(root, &mut flat);
    flat
}

fn caret_offset(buffer: &Buffer, caret: usize, line_width: f32) -> f32 {
    // O cosmic-text 0.19 não expõe a posição absoluta do glyph; acumula o
    // lápis com os avanços para reconstruir os limites de cada caret.
    let mut pen = 0.0f32;
    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            let x = pen + glyph.x_offset;
            if caret >= glyph.start && caret < glyph.end {
                return x;
            }
            if caret == glyph.end {
                return x + glyph.w;
            }
            pen = x + glyph.w;
        }
    }
    line_width
}

fn text_key(spec: &scene::TextSpec) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        spec.key,
        spec.size as i32,
        spec.rect.width as i32,
        spec.wrap,
        spec.weight,
        (spec.color[3] * 255.0) as i32
    )
}

/// O tique do relógio das fontes vivas: uma thread acorda o laço de eventos para
/// regar as fontes vencidas. O winit não tem timer e a janela parada não recebe
/// evento nenhum — sem isto a fonte viva só recarregaria no próximo clique.
#[derive(Debug)]
struct TiqueFonte;

/// De quanto em quanto tempo o laço pergunta se a câmera ou a localização já responderam.
const ESPERA_DO_APARELHO: Duration = Duration::from_millis(200);

pub struct Runner {
    root: Widget,
    app: App,
    inter: Interaction,
    /// Registro do `main.rs` gerado: qual tela está aberta, o histórico para trás
    /// e o estado que cada uma tinha.
    router: Router,
    gpu: Option<Gpu>,
    buffers: HashMap<String, TextCache>,
    shift: bool,
    ctrl: bool,
    transferencia: Transferencia,
    /// O gesto do primeiro dedo na tela; os outros são ignorados.
    dedo: Dedo,
    trocou_de_tela: bool,
    /// Quantos pedidos ao aparelho (câmera, localização) ainda não responderam.
    esperando: u32,
    dedo_id: Option<u64>,
    /// O sistema tirou a superfície (app no fundo): nada é pintado até voltar.
    suspenso: bool,
    last_position: PhysicalPosition<f64>,
    /// A ponte com o leitor de tela: recebe os eventos da janela, entrega a árvore que o
    /// `a11y` monta e só trabalha quando há alguém ouvindo.
    a11y: accesskit_winit::Adapter,
    /// O leitor acabou de pedir a árvore? É o que faz o laço publicá-la na hora, em vez de
    /// esperar o próximo quadro de um app parado.
    pede_arvore: Arc<AtomicBool>,
    // Última: o surface do wgpu mantém o próprio handle da janela e precisa
    // ser derrubado antes dela.
    window: Arc<Window>,
}

impl Runner {
    fn new(
        root: Widget,
        window: Arc<Window>,
        router: Router,
        fontes: HashMap<String, crate::data::Dataset>,
    ) -> Self {
        let mut app = App::new(HashMap::new());
        seed_state(&root, &mut app.state);
        let tem_dados = !fontes.is_empty();
        app.datasets = fontes;
        if tem_dados {
            // A tela já nasce mostrando o registro atual da fonte, não o texto do design.
            app.aplicar_ligacoes(&root);
        }
        let pede_arvore = Arc::new(AtomicBool::new(false));
        let ponte = Ponte {
            pede: pede_arvore.clone(),
        };
        // A janela ainda está invisível: é antes dela aparecer que a plataforma registra a
        // árvore acessível, senão o leitor nunca vê esta janela.
        let a11y = accesskit_winit::Adapter::with_direct_handlers(
            &window,
            ponte.clone(),
            ponte.clone(),
            ponte,
        );
        Self {
            root,
            app,
            inter: Interaction::default(),
            router,
            gpu: None,
            buffers: HashMap::new(),
            shift: false,
            ctrl: false,
            transferencia: Transferencia::default(),
            dedo: Dedo::default(),
            trocou_de_tela: false,
            esperando: 0,
            dedo_id: None,
            suspenso: false,
            last_position: PhysicalPosition::new(0.0, 0.0),
            a11y,
            pede_arvore,
            window,
        }
    }

    /// Pontos do desenho para pixels. No computador é o zoom do sistema; no celular o
    /// desenho é ampliado até caber inteiro na tela.
    fn scale(&self) -> f32 {
        if cfg!(target_os = "android") {
            zoom_para_caber(self.tamanho_util(), (self.root.width, self.root.height))
        } else {
            self.window.scale_factor() as f32
        }
    }

    fn dispatch(&mut self, fired: Vec<Fired>) {
        let flat = widgets_of(&self.root);
        for fired in fired {
            crate::action::atender_evento(flat[fired.widget], fired.event, &mut self.app);
        }
        if self.app.fontes_mudaram() {
            self.app.aplicar_ligacoes(&self.root);
        }
        self.atender_pedidos();
        self.apply_nav();
        self.window.request_redraw();
    }

    /// Manda ao aparelho o que o handler pediu.
    fn atender_pedidos(&mut self) {
        for pedido in self.app.tomar_pedidos() {
            match crate::aparelho::atender(&pedido) {
                Ok(true) => self.esperando += 1,
                Ok(false) => {}
                Err(aviso) => self.app.message(&aviso),
            }
        }
    }

    /// Entrega na tela o que o aparelho já respondeu. Devolve quando olhar de novo.
    fn receber_respostas(&mut self) -> Option<Instant> {
        if self.esperando == 0 {
            return None;
        }
        while let Some(resposta) = crate::aparelho::proxima_resposta() {
            self.esperando = self.esperando.saturating_sub(1);
            let destino = self.app.receber(resposta);
            let mudou = destino.and_then(|nome| {
                widgets_of(&self.root)
                    .iter()
                    .position(|widget| widget.name == nome)
            });
            match mudou {
                Some(widget) => self.dispatch(vec![Fired {
                    widget,
                    event: aether_core::EVENT_ON_CHANGE,
                }]),
                None => self.window.request_redraw(),
            }
        }
        (self.esperando > 0).then(|| Instant::now() + ESPERA_DO_APARELHO)
    }

    /// O tique do relógio das fontes vivas: rega as vencidas, deposita o que as
    /// threads devolveram e recoloca os valores na tela. Devolve se algo mudou —
    /// disparar uma leitura sozinha não pinta nada.
    fn tiquear(&mut self, vivas: &mut Vivas) -> bool {
        vivas.regar();
        let avisos = vivas.coletar(&mut self.app);
        if avisos.is_empty() {
            return false;
        }
        // A barra mostra uma linha só: fica o último aviso, que é o mais recente.
        if let Some(aviso) = avisos.last() {
            self.app.message(aviso);
        }
        if self.app.fontes_mudaram() {
            self.app.aplicar_ligacoes(&self.root);
        }
        self.window.request_redraw();
        true
    }

    /// Atende o `goto`/`push`/`back` que um handler pediu: troca a árvore, os
    /// tokens e o estado, e limpa o que estava em cima da mesa.
    fn apply_nav(&mut self) {
        let Some(root) = self.router.atender(&mut self.app) else {
            return;
        };
        self.root = root;
        self.inter = Interaction::default();
        // A rolagem arremessada era da tela que saiu. O dedo pode estar emprestado a
        // quem pediu a troca, então quem para é o próximo tique.
        self.trocou_de_tela = true;
        if self.app.tem_fontes() {
            self.app.aplicar_ligacoes(&self.root);
        }
        self.buffers.clear();
    }

    fn pointer_logical(&self, position: PhysicalPosition<f64>) -> (f32, f32) {
        let scale = self.scale();
        ((position.x as f32) / scale, (position.y as f32) / scale)
    }

    /// Área útil da janela em coordenadas lógicas — onde o root e a tela vivem.
    fn client_rect(&self) -> RectF {
        let scale = self.scale();
        let (largura, altura) = self.tamanho_util();
        RectF::new(
            0.0,
            0.0,
            (largura / scale).max(1.0),
            (altura / scale).max(1.0),
        )
    }

    /// Os pixels da janela em que o app pode desenhar. No celular a janela passa por baixo
    /// dos botões do sistema, e o que ficasse ali não se veria nem se tocaria.
    fn tamanho_util(&self) -> (f32, f32) {
        let tela = self.window.inner_size();
        #[cfg(target_os = "android")]
        if let Some(base) = crate::android::base_da_area_util() {
            return (tela.width as f32, altura_visivel(tela.height, base) as f32);
        }
        (tela.width as f32, tela.height as f32)
    }

    /// Os rect da tela como a janela os vê (âncora e flex pela mesma conta de
    /// [`crate::layout::resolve_na_janela`]), os pais, e os rect com o scroll aplicado.
    fn rects(&self) -> (Vec<RectF>, Vec<usize>, Vec<RectF>) {
        let area = self.client_rect();
        let (raw, parents) = crate::layout::resolve_na_janela(&self.root, area);
        let scrolled = crate::layout::apply_scroll(&raw, &parents, &self.inter.scrolls);
        (raw, parents, scrolled)
    }

    /// Caret mais próximo de `local_x` no texto do TextInput `name`.
    fn caret_at_x(&self, name: &str, local_x: f32) -> Option<usize> {
        let prefix = format!("{name}:edit|");
        let key = self.buffers.keys().find(|key| key.starts_with(&prefix))?;
        let entry = self.buffers.get(key)?;
        let mut best: Option<(f32, usize)> = None;
        let mut pen = 0.0f32;
        for run in entry.buffer.layout_runs() {
            for glyph in run.glyphs {
                let x = pen + glyph.x_offset;
                for (offset, caret) in [(x, glyph.start), (x + glyph.w, glyph.end)] {
                    let distance = (offset - local_x).abs();
                    if best.is_none_or(|(best, _)| distance < best) {
                        best = Some((distance, caret));
                    }
                }
                pen = x + glyph.w;
            }
        }
        best.map(|(_, caret)| caret)
    }

    fn on_cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        self.last_position = position;
        let point = self.pointer_logical(position);
        let flat = widgets_of(&self.root);
        let (_raw, _parents, rects) = self.rects();
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, point);
        // Arrasto sobre TextInput estende a seleção a partir da âncora.
        if let Some(index) = self.inter.text_drag
            && self.inter.focused == Some(index)
            && flat[index].kind == crate::widget::WidgetKind::TextInput
        {
            let local_x = point.0 - rects[index].x;
            if let Some(target) = self.caret_at_x(&flat[index].name, local_x) {
                let anchor = self.inter.anchor;
                self.inter.caret = target;
                self.inter.selection = (anchor != target).then_some((anchor, target));
                self.window.request_redraw();
            }
        }
        self.dispatch(fired);
    }

    fn on_wheel(&mut self, position: PhysicalPosition<f64>, delta: f64) -> bool {
        let point = self.pointer_logical(position);
        let flat = widgets_of(&self.root);
        let (raw, parents, _scrolled) = self.rects();
        let (moved, fired) = interact::wheel(
            &mut self.inter,
            &flat,
            &raw,
            &parents,
            &self.app,
            point,
            delta as f32,
        );
        self.dispatch(fired);
        if moved {
            self.window.request_redraw();
        }
        moved
    }

    /// Toque longo e rolagem arremessada andam com o relógio, não com eventos.
    fn tique_do_dedo(&mut self) -> Option<Instant> {
        if std::mem::take(&mut self.trocou_de_tela) {
            self.dedo.parar();
        }
        let mut dedo = std::mem::take(&mut self.dedo);
        let proximo = dedo.tique(self, Instant::now());
        self.dedo = dedo;
        proximo
    }

    fn on_mouse_button(&mut self, state: ElementState, button: MouseButton) {
        if button != MouseButton::Left {
            return;
        }
        let flat = widgets_of(&self.root);
        let (_raw, parents, rects) = self.rects();
        let point = self.pointer_logical(self.last_position);
        let fired = match state {
            ElementState::Pressed => {
                let fired =
                    interact::pointer_down(&mut self.inter, &flat, &rects, &mut self.app, point);
                // Clique posiciona o caret no ponto exato do texto.
                if let Some(index) = self.inter.text_drag
                    && self.inter.focused == Some(index)
                {
                    let local_x = point.0 - rects[index].x;
                    if let Some(caret) = self.caret_at_x(&flat[index].name, local_x) {
                        self.inter.caret = caret;
                        self.inter.anchor = caret;
                    }
                }
                fired
            }
            ElementState::Released => interact::pointer_up(
                &mut self.inter,
                &flat,
                &rects,
                &parents,
                &mut self.app,
                point,
            ),
        };
        self.dispatch(fired);
    }

    fn on_keyboard(&mut self, input: KeyEvent) {
        if input.state != ElementState::Pressed {
            return;
        }
        let shift = self.shift;
        let flat = widgets_of(&self.root);
        // Tab/Shift+Tab funcionam mesmo sem foco anterior.
        if input.logical_key == Key::Named(NamedKey::Tab) {
            let fired =
                interact::tecla_tab(&mut self.inter, &self.root, &mut self.app, self.ctrl, shift);
            self.dispatch(fired);
            return;
        }
        let Some(index) = self.inter.focused else {
            return;
        };
        let widget = flat[index];
        if self.ctrl {
            let key = match &input.logical_key {
                Key::Character(ch) => ch.to_lowercase(),
                _ => String::new(),
            };
            match key.as_str() {
                "a" => {
                    let length = self
                        .app
                        .text(&widget.name)
                        .map_or(0, |text| text.chars().count());
                    self.inter.selection = (length > 0).then_some((0, length));
                    self.inter.caret = length;
                    self.window.request_redraw();
                    return;
                }
                "c" | "x" => {
                    if let Some(text) = interact::selected_text(&self.app, widget, &self.inter) {
                        self.transferencia.copiar(text);
                    }
                    if key == "x"
                        && interact::delete_selection(&mut self.app, widget, &mut self.inter)
                    {
                        let fired = vec![Fired {
                            widget: index,
                            event: aether_core::EVENT_ON_CHANGE,
                        }];
                        self.dispatch(fired);
                        return;
                    }
                    self.window.request_redraw();
                    return;
                }
                "v" => {
                    if let Some(text) = self.transferencia.colar() {
                        let fired = interact::type_text(
                            &mut self.app,
                            widget,
                            &mut self.inter,
                            index,
                            &text,
                        );
                        self.dispatch(fired);
                    }
                    return;
                }
                _ => {}
            }
        }
        let fired: Vec<Fired> = if let Some(text) = input
            .text
            .as_deref()
            // Enter chega como texto "\r"; caracteres de controle não são input.
            .filter(|text| !text.is_empty() && !text.chars().all(char::is_control))
        {
            interact::type_text(&mut self.app, widget, &mut self.inter, index, text)
        } else {
            match input.logical_key {
                Key::Named(NamedKey::Backspace) => {
                    interact::backspace(&mut self.app, widget, &mut self.inter, index)
                }
                Key::Named(NamedKey::Delete) => {
                    interact::delete_forward(&mut self.app, widget, &mut self.inter, index)
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    interact::move_caret(widget, &self.app, &mut self.inter, -1, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::ArrowRight) => {
                    interact::move_caret(widget, &self.app, &mut self.inter, 1, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::Home) => {
                    let delta = -(self.inter.caret as isize);
                    interact::move_caret(widget, &self.app, &mut self.inter, delta, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::End) => {
                    let length = self
                        .app
                        .text(&widget.name)
                        .map_or(0, |text| text.chars().count());
                    let delta = length as isize - self.inter.caret as isize;
                    interact::move_caret(widget, &self.app, &mut self.inter, delta, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::Enter) => interact::enter(&flat, &mut self.app, index),
                Key::Named(NamedKey::Escape) => interact::blur(&mut self.inter, &flat),
                _ => Vec::new(),
            }
        };
        self.dispatch(fired);
    }

    fn fisico(&self, ponto: (f32, f32)) -> PhysicalPosition<f64> {
        let escala = self.scale();
        PhysicalPosition::new(f64::from(ponto.0 * escala), f64::from(ponto.1 * escala))
    }

    fn on_touch(&mut self, toque: Touch) {
        // Um dedo por vez.
        if toque.phase == TouchPhase::Started && self.dedo_id.is_none() {
            self.dedo_id = Some(toque.id);
        }
        if self.dedo_id != Some(toque.id) {
            return;
        }
        let ponto = self.pointer_logical(toque.location);
        let mut dedo = std::mem::take(&mut self.dedo);
        match toque.phase {
            TouchPhase::Started => dedo.baixo(self, ponto),
            TouchPhase::Moved => dedo.mover(self, ponto),
            TouchPhase::Ended => dedo.cima(self, ponto),
            TouchPhase::Cancelled => dedo.cancelar(self),
        }
        self.dedo = dedo;
        if matches!(toque.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.dedo_id = None;
            // Sem cursor, nada fica com a cara de "o mouse está em cima".
            let fora = self.fisico(crate::toque::FORA);
            self.on_cursor_moved(fora);
            #[cfg(target_os = "android")]
            self.ajustar_teclado();
        }
    }

    /// O teclado aparece quando o toque caiu num campo de escrever.
    #[cfg(target_os = "android")]
    fn ajustar_teclado(&self) {
        let escreve = self.inter.focused.is_some_and(|i| {
            matches!(
                widgets_of(&self.root)[i].kind,
                crate::widget::WidgetKind::TextInput | crate::widget::WidgetKind::Memo
            )
        });
        crate::android::teclado(escreve);
    }

    /// O botão **Voltar** do aparelho. `false` quando não há para onde: o app sai.
    fn voltar(&mut self) -> bool {
        if self.router.historico().is_empty() {
            return false;
        }
        self.app.back();
        self.apply_nav();
        self.window.request_redraw();
        true
    }

    /// A superfície vai embora quando o app vai para o fundo; a tela e o que foi
    /// digitado ficam.
    fn dormir(&mut self) {
        self.suspenso = true;
        self.gpu = None;
        self.buffers.clear();
    }

    fn acordar(&mut self) {
        self.suspenso = false;
        self.window.request_redraw();
    }

    fn on_ime(&mut self, text: String) {
        let Some(index) = self.inter.focused else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let flat = widgets_of(&self.root);
        let fired = interact::type_text(&mut self.app, flat[index], &mut self.inter, index, &text);
        self.dispatch(fired);
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.surface_config.width = size.width.max(1);
            gpu.surface_config.height = size.height.max(1);
            gpu.surface.configure(&gpu.device, &gpu.surface_config);
        }
        self.window.request_redraw();
    }

    fn init_gpu(&mut self) {
        let size = self.window.inner_size();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance
            .create_surface(Arc::clone(&self.window))
            .expect("surface wgpu");
        let (adapter, device, queue) = pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("adapter wgpu");
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .expect("device wgpu");
            (adapter, device, queue)
        });
        let capabilities = surface.get_capabilities(&adapter);
        let (superficie, formato) = formatos_da_superficie(&capabilities.formats);
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: superficie,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            // Pedir `Opaque` derruba o app em Android que só oferece `Inherit`.
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: if formato == superficie {
                vec![]
            } else {
                vec![formato]
            },
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);
        let cache = Cache::new(&device);
        let viewport = Viewport::new(&device, &cache);
        let mut atlas = atlas_de_texto(&device, &queue, &cache, formato);
        let text_renderer =
            TextRenderer::new(&mut atlas, &device, wgpu::MultisampleState::default(), None);
        let quad_pipeline = pipeline_dos_quads(&device, formato);
        let (corner_buffer, index_buffer) = malha_do_quad(&device);
        let imagens = PintorDeImagens::novo(&device, formato);
        self.gpu = Some(Gpu {
            instance,
            device,
            queue,
            surface,
            surface_config,
            formato,
            cache,
            font_system: fontes_do_sistema(),
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            text_renderer,
            quad_pipeline,
            imagens,
            corner_buffer,
            index_buffer,
        });
    }

    fn draw(&mut self) {
        if self.suspenso {
            return;
        }
        if self.gpu.is_none() {
            self.init_gpu();
        }
        let (_raw, _parents, rects) = self.rects();
        let scale = self.scale();
        let gpu = self.gpu.as_mut().expect("gpu inicializado");
        let size = self.window.inner_size();
        gpu.viewport.update(
            &gpu.queue,
            Resolution {
                width: size.width,
                height: size.height,
            },
        );

        let flat = widgets_of(&self.root);
        let scene: Scene = scene::build(&self.root, &flat, &rects, &self.app, &self.inter);
        gpu.imagens
            .preparar(&gpu.device, &gpu.queue, &scene.imagens);

        for spec in scene.texts.iter() {
            let key = text_key(spec);
            let alpha = (spec.color[3] * 255.0).clamp(0.0, 255.0) as u8;
            let entry = self.buffers.entry(key).or_insert_with(|| TextCache {
                signature: (String::new(), 0.0, false, 400, 0, (0, 0)),
                buffer: Buffer::new(
                    &mut gpu.font_system,
                    Metrics::new(spec.size, spec.size * 1.35),
                ),
            });
            let signature = (
                spec.text.clone(),
                spec.size,
                spec.wrap,
                spec.weight,
                alpha as u32,
                // A quebra de linha depende da caixa: redimensionar a janela refaz as linhas.
                if spec.wrap {
                    (spec.rect.width as u32, spec.rect.height as u32)
                } else {
                    (0, 0)
                },
            );
            if entry.signature != signature {
                entry.buffer.set_size(
                    spec.wrap.then_some(spec.rect.width),
                    spec.wrap.then_some(spec.rect.height),
                );
                entry.buffer.set_text(
                    &spec.text,
                    &Attrs::new()
                        .family(Family::SansSerif)
                        .weight(Weight(spec.weight))
                        .color(GlyphColor::rgba(
                            (spec.color[0] * 255.0) as u8,
                            (spec.color[1] * 255.0) as u8,
                            (spec.color[2] * 255.0) as u8,
                            alpha,
                        ))
                        .metrics(Metrics::new(spec.size, spec.size * 1.35)),
                    Shaping::Advanced,
                    None,
                );
                entry.buffer.shape_until_scroll(&mut gpu.font_system, false);
                entry.signature = signature;
            }
        }

        let mut areas: Vec<TextArea<'_>> = Vec::new();
        let mut caret_quads: Vec<(scene::Quad, Option<RectF>)> = Vec::new();
        for (spec, clip) in scene.texts.iter().zip(&scene.text_clips) {
            let entry = self.buffers.get(&text_key(spec)).expect("buffer de texto");
            let line_width = entry
                .buffer
                .layout_runs()
                .next()
                .map_or(0.0, |run| run.line_w);
            let left = if spec.center {
                spec.rect.x + ((spec.rect.width - line_width) / 2.0).max(0.0)
            } else {
                spec.rect.x
            };
            let varias = spec.wrap && entry.buffer.layout_runs().nth(1).is_some();
            let top = if spec.topo || varias {
                spec.rect.y
            } else {
                spec.rect.y + (spec.rect.height - spec.size * 1.35) / 2.0
            };
            // Realce da seleção do TextInput focado, desenhado atrás do texto.
            if let Some((start, end)) = self.inter.selection
                && self
                    .inter
                    .focused
                    .is_some_and(|i| format!("{}:edit", flat[i].name) == spec.key)
            {
                let (a, b) = (start.min(end), start.max(end));
                let x0 = caret_offset(&entry.buffer, a, line_width);
                let x1 = caret_offset(&entry.buffer, b, line_width);
                if x1 > x0 {
                    caret_quads.push((
                        scene::Quad {
                            rect: RectF::new(
                                left + x0,
                                spec.rect.y + 4.0,
                                x1 - x0,
                                spec.rect.height - 8.0,
                            ),
                            fill: spec.highlight,
                            radius: 2.0,
                            border_width: 0.0,
                            border: scene::TRANSPARENT,
                            shape: Shape::Rect,
                            shadow: scene::TRANSPARENT,
                        },
                        *clip,
                    ));
                }
            }
            if let Some(caret) = spec.caret {
                let offset = caret_offset(&entry.buffer, caret, line_width);
                caret_quads.push((
                    scene::Quad {
                        rect: RectF::new(
                            spec.rect.x + offset,
                            spec.rect.y + 4.0,
                            2.0,
                            spec.rect.height - 8.0,
                        ),
                        fill: spec.accent,
                        radius: 0.0,
                        border_width: 0.0,
                        border: scene::TRANSPARENT,
                        shape: Shape::Rect,
                        shadow: scene::TRANSPARENT,
                    },
                    *clip,
                ));
            }
            let bounds = clip.map_or(spec.rect, |clip| RectF {
                x: spec.rect.x.max(clip.x),
                y: spec.rect.y.max(clip.y),
                width: (spec.rect.right().min(clip.right()) - spec.rect.x.max(clip.x)).max(0.0),
                height: (spec.rect.bottom().min(clip.bottom()) - spec.rect.y.max(clip.y)).max(0.0),
            });
            areas.push(TextArea {
                buffer: &entry.buffer,
                left: left * scale,
                top: top * scale,
                scale,
                bounds: TextBounds {
                    left: (bounds.x * scale) as i32,
                    top: (bounds.y * scale) as i32,
                    right: (bounds.right() * scale) as i32,
                    bottom: (bounds.bottom() * scale) as i32,
                },
                default_color: GlyphColor::rgb(255, 255, 255),
                custom_glyphs: &[],
            });
        }

        if let Err(error) = gpu.text_renderer.prepare(
            &gpu.device,
            &gpu.queue,
            &mut gpu.font_system,
            &mut gpu.atlas,
            &gpu.viewport,
            areas,
            &mut gpu.swash_cache,
        ) {
            eprintln!("aether-runtime: texto: {error}");
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.window.request_redraw();
                return;
            }
            // `Suboptimal` traz um quadro junto, e o `configure` derruba o app enquanto ele
            // estiver vivo — é o que chega ao restaurar a janela minimizada. Por isso o
            // estado ganha nome e é solto antes.
            estado @ (wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Suboptimal(_)
            | wgpu::CurrentSurfaceTexture::Lost) => {
                drop(estado);
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                self.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(gpu.formato),
            ..Default::default()
        });
        let limpeza = cor_de_limpeza(self.root.base_style().background);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(limpeza),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let viewport = [size.width as f32, size.height as f32, 0.0, 0.0];
            let mut instances: Vec<f32> = Vec::new();
            let por_cima = scene.quads_por_cima.min(scene.quads.len());
            let quads = scene.quads.iter().zip(&scene.quad_clips);
            for (quad, clip) in quads.clone().take(por_cima) {
                quad_instance(quad, *clip, scale, viewport, &mut instances);
            }
            // As fotos ficam sobre o desenho e debaixo da lista suspensa e do aviso.
            if !scene.imagens.is_empty() {
                pintar_quads(
                    &gpu.device,
                    &mut pass,
                    &gpu.quad_pipeline,
                    &gpu.corner_buffer,
                    &gpu.index_buffer,
                    &instances,
                );
                instances.clear();
                gpu.imagens.pintar(
                    &gpu.device,
                    &mut pass,
                    &gpu.corner_buffer,
                    &gpu.index_buffer,
                    &scene.imagens,
                    &scene.recortes_das_imagens,
                    scale,
                    (viewport[0], viewport[1]),
                );
            }
            for (quad, clip) in quads.skip(por_cima) {
                quad_instance(quad, *clip, scale, viewport, &mut instances);
            }
            for (quad, clip) in &caret_quads {
                quad_instance(quad, *clip, scale, viewport, &mut instances);
            }
            pintar_quads(
                &gpu.device,
                &mut pass,
                &gpu.quad_pipeline,
                &gpu.corner_buffer,
                &gpu.index_buffer,
                &instances,
            );
            if let Err(error) = gpu
                .text_renderer
                .render(&gpu.atlas, &gpu.viewport, &mut pass)
            {
                eprintln!("aether-runtime: texto: {error}");
            }
        }
        gpu.queue.submit(Some(encoder.finish()));
        gpu.queue.present(frame);
        gpu.atlas.trim();
        let (_raw, _pais, rects) = self.rects();
        self.publicar_fala(&rects);
    }

    /// Entrega a árvore da tela ao leitor de tela. `update_if_active` é a porta: sem
    /// alguém ouvindo, o closure não roda e a tela custa o quadro de sempre.
    fn publicar_fala(&mut self, rects: &[RectF]) {
        let titulo = self.window.title();
        let foco = self.inter.focused;
        let Self {
            a11y, root, app, ..
        } = self;
        a11y.update_if_active(|| crate::a11y::arvore(&titulo, root, rects, app, foco));
    }

    /// O caminho do AccessKit: cada evento do sistema passa pela ponte — é por ali que a
    /// plataforma pergunta pela árvore — e um pedido novo publica na hora, no mesmo recado.
    fn falar_evento(&mut self, event: &WindowEvent) {
        let window = self.window.clone();
        self.a11y.process_event(&window, event);
        if self.pede_arvore.swap(false, Ordering::Relaxed) {
            let (_raw, _pais, rects) = self.rects();
            self.publicar_fala(&rects);
            self.window.request_redraw();
        }
    }
}

impl Tocavel for Runner {
    fn apertar(&mut self, ponto: (f32, f32)) {
        let onde = self.fisico(ponto);
        self.on_cursor_moved(onde);
        self.on_mouse_button(ElementState::Pressed, MouseButton::Left);
    }

    fn arrastar(&mut self, ponto: (f32, f32)) {
        let onde = self.fisico(ponto);
        self.on_cursor_moved(onde);
    }

    fn soltar(&mut self, ponto: (f32, f32)) {
        let onde = self.fisico(ponto);
        self.on_cursor_moved(onde);
        self.on_mouse_button(ElementState::Released, MouseButton::Left);
    }

    fn arrastando_controle(&self) -> bool {
        self.inter.slider_drag.is_some()
    }

    fn rolar(&mut self, ponto: (f32, f32), delta: f32) -> bool {
        let onde = self.fisico(ponto);
        self.on_wheel(onde, f64::from(delta))
    }

    fn toque_longo(&mut self) -> bool {
        let flat = widgets_of(&self.root);
        let fired = interact::toque_longo(&mut self.inter, &flat);
        let respondeu = !fired.is_empty();
        if respondeu {
            self.dispatch(fired);
        }
        respondeu
    }

    fn deslizar(&mut self, inicio: (f32, f32), lado: Lado) {
        let flat = widgets_of(&self.root);
        let (_raw, _parents, rects) = self.rects();
        let fired = interact::deslizou(&flat, &rects, &mut self.app, inicio, lado);
        self.dispatch(fired);
    }
}

/// O que o adapter chama quando um leitor de tela acorda. A árvore nasce da tela pintada,
/// então não há nada guardado aqui: o pedido vira um flag para o laço publicar no recado a
/// caminho, e os pedidos de ação não têm efeito — quem age é o teclado do próprio app.
#[derive(Clone)]
struct Ponte {
    pede: Arc<AtomicBool>,
}

impl accesskit::ActivationHandler for Ponte {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.pede.store(true, Ordering::Relaxed);
        None
    }
}

impl accesskit::ActionHandler for Ponte {
    /// Nenhum pedido de ação tem efeito daqui: apertar um botão é o teclado e o mouse do
    /// app fazerem, não a árvore. Um dia o `SetFocus` move o foco do runtime.
    fn do_action(&mut self, _pedido: accesskit::ActionRequest) {}
}

impl accesskit::DeactivationHandler for Ponte {
    fn deactivate_accessibility(&mut self) {}
}

/// A área de transferência do computador. No Android ainda não há: copiar e colar não
/// fazem nada.
#[derive(Default)]
struct Transferencia {
    #[cfg(not(target_os = "android"))]
    area: Option<arboard::Clipboard>,
}

impl Transferencia {
    #[cfg(not(target_os = "android"))]
    fn abrir(&mut self) -> Option<&mut arboard::Clipboard> {
        self.area = self.area.take().or_else(|| arboard::Clipboard::new().ok());
        self.area.as_mut()
    }

    #[cfg(not(target_os = "android"))]
    fn copiar(&mut self, texto: String) {
        if let Some(area) = self.abrir() {
            let _ = area.set_text(texto);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn colar(&mut self) -> Option<String> {
        self.abrir()?.get_text().ok()
    }

    #[cfg(target_os = "android")]
    fn copiar(&mut self, _texto: String) {}

    #[cfg(target_os = "android")]
    fn colar(&mut self) -> Option<String> {
        None
    }
}

/// Quanto ampliar o desenho para ele caber inteiro na tela. Sobrando espaço num dos
/// lados, as âncoras o usam.
fn zoom_para_caber(tela: (f32, f32), desenho: (f32, f32)) -> f32 {
    let zoom = (tela.0 / desenho.0.max(1.0)).min(tela.1 / desenho.1.max(1.0));
    if zoom > 0.0 { zoom } else { 1.0 }
}

/// Quanto da janela o app usa, dado onde termina a área útil que o sistema informa. A barra
/// de botões come um pedaço pequeno; o teclado também encolhe essa área, mas passa por cima
/// da tela em vez de diminuir o desenho.
#[cfg(any(target_os = "android", test))]
fn altura_visivel(janela: u32, base: i32) -> u32 {
    match u32::try_from(base) {
        Ok(base) if base < janela && janela - base <= janela / 6 => base,
        _ => janela,
    }
}

/// As fontes do sistema. No Android o `fontdb` não sabe onde procurar.
fn fontes_do_sistema() -> FontSystem {
    #[allow(unused_mut)]
    let mut fontes = FontSystem::new();
    #[cfg(target_os = "android")]
    {
        let banco = fontes.db_mut();
        banco.load_fonts_dir("/system/fonts");
        banco.set_sans_serif_family("Roboto");
    }
    fontes
}

struct Application {
    title: String,
    root: Option<Widget>,
    screens: Vec<(String, ScreenFn)>,
    current: String,
    /// Fontes abertas quando o manifesto do app declara dados.
    fontes: HashMap<String, crate::data::Dataset>,
    /// O relógio das fontes vivas, quando o manifesto declara alguma com prazo.
    vivas: Option<Arc<Mutex<Vivas>>>,
    runner: Option<Runner>,
}

/// Um laço só para todo app. O aviso [`TiqueFonte`] vem das threads das fontes vivas; sem
/// fonte viva ele só nunca chega.
impl ApplicationHandler<TiqueFonte> for Application {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        abrir_janela(self, event_loop);
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(runner) = self.runner.as_mut() {
            runner.dormir();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        atender_evento(self, event_loop, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let proximo = self.runner.as_mut().and_then(|runner| {
            let resposta = runner.receber_respostas();
            [runner.tique_do_dedo(), resposta]
                .into_iter()
                .flatten()
                .min()
        });
        event_loop.set_control_flow(match proximo {
            Some(quando) => ControlFlow::WaitUntil(quando),
            None => ControlFlow::Wait,
        });
    }

    /// O relógio falou: rega as fontes vencidas e pinta o que as threads devolveram.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: TiqueFonte) {
        let Some(vivas) = self.vivas.clone() else {
            return;
        };
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        // Só o relógio segura a trava, e só para ler `proxima()` — o tique não espera
        // nada que prenda a janela.
        if let Ok(mut vivas) = vivas.lock() {
            runner.tiquear(&mut vivas);
        }
    }
}

/// Cria a janela e o runner quando o laço acorda.
fn abrir_janela(app: &mut Application, event_loop: &ActiveEventLoop) {
    if let Some(runner) = app.runner.as_mut() {
        runner.acordar();
        return;
    }
    let router = Router::novo(
        &std::mem::take(&mut app.current),
        std::mem::take(&mut app.screens),
    );
    let root = match app.root.take() {
        Some(root) => root,
        None => router
            .abrir_inicio()
            .expect("a tela inicial está no registro"),
    };
    let attributes = Window::default_attributes()
        .with_visible(false)
        .with_title(app.title.clone())
        .with_inner_size(Size::Logical(LogicalSize::new(
            root.width.max(240.0) as f64,
            root.height.max(320.0) as f64,
        )));
    let window = Arc::new(event_loop.create_window(attributes).expect("janela winit"));
    app.runner = Some(Runner::new(
        root,
        window.clone(),
        router,
        std::mem::take(&mut app.fontes),
    ));
    window.set_visible(true);
}

/// O que a janela faz com cada evento do sistema.
fn atender_evento(app: &mut Application, event_loop: &ActiveEventLoop, event: WindowEvent) {
    let Some(runner) = app.runner.as_mut() else {
        return;
    };
    runner.falar_evento(&event);
    match event {
        WindowEvent::CloseRequested => event_loop.exit(),
        WindowEvent::Resized(size) => runner.resize(size),
        WindowEvent::RedrawRequested => runner.draw(),
        WindowEvent::CursorMoved { position, .. } => runner.on_cursor_moved(position),
        WindowEvent::MouseInput { state, button, .. } => runner.on_mouse_button(state, button),
        WindowEvent::Touch(toque) => runner.on_touch(toque),
        WindowEvent::MouseWheel { delta, .. } => {
            let amount = match delta {
                winit::event::MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * 40.0,
                winit::event::MouseScrollDelta::PixelDelta(position) => -position.y,
            };
            let position = runner.last_position;
            runner.on_wheel(position, amount);
        }
        WindowEvent::KeyboardInput { event, .. } => {
            if event.logical_key == Key::Named(NamedKey::BrowserBack) {
                if event.state == ElementState::Pressed && !runner.voltar() {
                    event_loop.exit();
                }
            } else {
                runner.on_keyboard(event);
            }
        }
        WindowEvent::ModifiersChanged(modifiers) => {
            runner.shift = modifiers.state().shift_key();
            runner.ctrl = modifiers.state().control_key();
        }
        WindowEvent::Ime(Ime::Commit(text)) => runner.on_ime(text),
        _ => {}
    }
}

/// Abre a janela desktop com a tela gerada.
pub fn run(title: &str, root: Widget) {
    run_styled(title, root, &crate::style::StyleContext::default());
}

/// Abre a janela com o app inteiro do projeto: a tela inicial e o registro que
/// o `goto`/`push`/`back` dos handlers consulta. Chamado pelo `main.rs` gerado.
pub fn run_project(title: &str, start: &str, screens: &[(&str, ScreenFn)]) {
    open_project(title, start, screens, HashMap::new());
}

/// Igual a [`run_project`], com as fontes do manifesto abertas — é a entrada do
/// `main.rs` gerado quando o projeto declara dados.
pub fn run_project_data(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: Vec<(&str, crate::data::Dataset)>,
) {
    let abertas: HashMap<String, crate::data::Dataset> = fontes
        .into_iter()
        .map(|(nome, dataset)| (nome.to_string(), dataset))
        .collect();
    open_project(title, start, screens, abertas);
}

/// Igual a [`run_project_data`], mas com o relógio das fontes vivas: quando o prazo
/// do manifesto vence, a origem é lida de novo numa thread e a tela acompanha — até
/// com a janela parada. É a entrada do `main.rs` gerado quando o projeto declara
/// alguma fonte viva (conector + `ttl`).
pub fn run_project_vivo(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: Vec<(&str, crate::data::Dataset)>,
    vivas: Vec<(&str, &str, u32)>,
    leitor: crate::vivo::Leitor,
) {
    let event_loop = novo_laco();
    let proxy = event_loop.create_proxy();
    let despertar: Despertar = Arc::new(move || proxy.send_event(TiqueFonte).is_ok());
    let relogio = Arc::new(Mutex::new(
        Vivas::novas(vivas, leitor).acordar(Arc::clone(&despertar)),
    ));
    crate::vivo::vigiar(Arc::clone(&relogio), despertar);
    let abertas: HashMap<String, crate::data::Dataset> = fontes
        .into_iter()
        .map(|(nome, dataset)| (nome.to_string(), dataset))
        .collect();
    let app = monta(title, start, screens, abertas, Some(relogio));
    rodar(event_loop, app);
}

fn monta(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: HashMap<String, crate::data::Dataset>,
    vivas: Option<Arc<Mutex<Vivas>>>,
) -> Application {
    let registro: Vec<(String, ScreenFn)> = screens
        .iter()
        .map(|(nome, build)| (nome.to_string(), *build))
        .collect();
    let atual = registro
        .iter()
        .find(|(nome, _)| nome == start)
        .or(registro.first())
        .expect("o projeto precisa de ao menos uma tela")
        .0
        .clone();
    Application {
        title: title.to_string(),
        root: None,
        screens: registro,
        current: atual,
        fontes,
        vivas,
        runner: None,
    }
}

fn rodar(event_loop: EventLoop<TiqueFonte>, mut app: Application) {
    let laco = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Err(error) = event_loop.run_app(&mut app) {
            eprintln!("aether-runtime: event loop: {error}");
        }
    }));
    // No Android a atividade fecha mas o processo fica; o winit não cria um segundo laço
    // nele, então reabrir o app derrubaria. O processo encerra junto, também na falha.
    if cfg!(target_os = "android") {
        if laco.is_err() {
            // A mensagem da falha sai para o log do aparelho por outra thread.
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::process::exit(1);
        }
        std::process::exit(0);
    }
    if let Err(falha) = laco {
        std::panic::resume_unwind(falha);
    }
}

fn novo_laco() -> EventLoop<TiqueFonte> {
    #[allow(unused_mut)]
    let mut construtor = EventLoop::<TiqueFonte>::with_user_event();
    #[cfg(target_os = "android")]
    crate::android::no_laco(&mut construtor);
    construtor.build().expect("winit event loop")
}

fn open_project(
    title: &str,
    start: &str,
    screens: &[(&str, ScreenFn)],
    fontes: HashMap<String, crate::data::Dataset>,
) {
    let app = monta(title, start, screens, fontes, None);
    rodar(novo_laco(), app);
}

/// Igual a [`run`], mas com os tokens e a biblioteca de classes do documento —
/// é o que o `main.rs` gerado chama.
pub fn run_styled(title: &str, mut root: Widget, context: &crate::style::StyleContext) {
    context.resolve(&mut root);
    let app = Application {
        title: title.to_string(),
        root: Some(root),
        screens: Vec::new(),
        current: String::new(),
        fontes: HashMap::new(),
        vivas: None,
        runner: None,
    };
    rodar(novo_laco(), app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_barra_de_botoes_encolhe_o_app_e_o_teclado_nao() {
        assert_eq!(altura_visivel(2257, 2131), 2131);
        assert_eq!(altura_visivel(2257, 1300), 2257, "teclado aberto");
        // Antes de o sistema informar, ou informando mais que a janela, vale a janela.
        assert_eq!(altura_visivel(2257, 0), 2257);
        assert_eq!(altura_visivel(2257, 2400), 2257);
    }

    #[test]
    fn o_desenho_cabe_inteiro_na_tela_do_celular() {
        // Em pé manda a largura, e a altura que sobra fica para as âncoras.
        assert_eq!(zoom_para_caber((1080.0, 2400.0), (360.0, 640.0)), 3.0);
        // Deitado manda a altura.
        assert_eq!(zoom_para_caber((2400.0, 1080.0), (360.0, 640.0)), 1.6875);
        // Antes de haver superfície não há o que ampliar.
        assert_eq!(zoom_para_caber((0.0, 0.0), (360.0, 640.0)), 1.0);
    }
    use wgpu::TextureFormat::{
        Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float,
    };

    /// 256 px × 4 bytes: a linha de cópia já nasce alinhada.
    const LARGURA: u32 = 256;
    const ALTURA: u32 = 128;

    #[test]
    fn a_vista_pintada_nunca_codifica_srgb() {
        // O que o Windows oferece: a `Srgb` vem primeiro, e era ela a escolhida.
        let windows = [Bgra8UnormSrgb, Rgba8UnormSrgb, Bgra8Unorm, Rgba8Unorm];
        assert_eq!(formatos_da_superficie(&windows), (Bgra8Unorm, Bgra8Unorm));
        assert_eq!(
            formatos_da_superficie(&[Rgba16Float, Rgba8Unorm]),
            (Rgba8Unorm, Rgba8Unorm)
        );
        assert_eq!(
            formatos_da_superficie(&[Bgra8UnormSrgb]),
            (Bgra8UnormSrgb, Bgra8Unorm)
        );
    }

    /// Pinta numa textura, com o pipeline, a limpeza e o atlas do app, e lê o pixel de
    /// volta: só a GPU diz se houve codificação dupla.
    #[test]
    fn o_pixel_pintado_e_a_cor_do_documento() {
        let Some((device, queue)) = gpu_de_teste() else {
            eprintln!("sem adaptador de GPU: a pintura não foi conferida");
            return;
        };
        // Os dois caminhos: superfície sem `Srgb`, e só `Srgb` pintada por uma vista.
        for oferecidos in [&[Rgba8UnormSrgb, Rgba8Unorm][..], &[Rgba8UnormSrgb][..]] {
            let quadro = pintar(&device, &queue, oferecidos);
            let pixel = |x: u32, y: u32| {
                let i = ((y * LARGURA + x) * 4) as usize;
                [quadro[i], quadro[i + 1], quadro[i + 2]]
            };
            let perto = |lido: [u8; 3], esperado: [u8; 3]| {
                assert!(
                    lido.iter().zip(esperado).all(|(a, b)| a.abs_diff(b) <= 2),
                    "{oferecidos:?}: pintou {lido:?}, o documento pede {esperado:?}"
                );
            };
            // O miolo do traço é o pixel mais escuro da letra: a cobertura é total.
            let traco = |esquerda: u32| {
                (esquerda..esquerda + 56)
                    .flat_map(|x| (56..ALTURA).map(move |y| pixel(x, y)))
                    .min_by_key(|p| p.iter().map(|&c| u32::from(c)).sum::<u32>())
                    .expect("a área tem pixels")
            };

            assert_eq!(pixel(16, 16), [0x25, 0x63, 0xEB], "quad opaco");
            assert_eq!(pixel(224, 64), [0xED, 0xF1, 0xF4], "cor de limpeza");
            // `#2563EB` a 24% (o realce da linha marcada) sobre branco, misturado em sRGB.
            perto(pixel(56, 16), [203, 218, 250]);
            // Sombra preta a 50% sobre branco.
            perto(pixel(136, 16), [128, 128, 128]);
            // Canto reto com borda: o miolo continua sendo o fundo, a beirada é a borda.
            assert_eq!(pixel(172, 16), [0x25, 0x63, 0xEB], "miolo");
            assert_eq!(pixel(160, 16), [0xEA, 0x58, 0x0C], "borda");
            assert_eq!(traco(8), [0x25, 0x63, 0xEB], "texto");
            perto(traco(72), [146, 177, 245]);
        }
    }

    fn gpu_de_teste() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .ok()?;
            adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .ok()
        })
    }

    /// A foto passa pelo shader próprio: confere cor, encaixe e recorte na placa.
    #[test]
    fn a_foto_sai_com_as_cores_dela_inteira_e_recortada() {
        const LADO: u32 = 64;
        let Some((device, queue)) = gpu_de_teste() else {
            return;
        };
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join("foto.png");
        // Deitada, 2 por 1: metade vermelha, metade azul.
        image::RgbaImage::from_fn(32, 16, |x, _| {
            image::Rgba(if x < 16 {
                [200, 10, 20, 255]
            } else {
                [10, 20, 200, 255]
            })
        })
        .save(&arquivo)
        .unwrap();
        let formato = wgpu::TextureFormat::Rgba8Unorm;
        let mut pintor = PintorDeImagens::novo(&device, formato);
        let (cantos, indices) = malha_do_quad(&device);
        let imagens = [scene::ImagemNaCena {
            caminho: arquivo.to_string_lossy().into_owned(),
            rect: RectF::new(0.0, 0.0, LADO as f32, LADO as f32),
            raio: 0.0,
        }];
        pintor.preparar(&device, &queue, &imagens);
        let pintar = |recorte: Option<RectF>| {
            let textura = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: LADO,
                    height: LADO,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
            let destino = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(LADO * LADO * 4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &vista,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let tela = (LADO as f32, LADO as f32);
                pintor.pintar(
                    &device,
                    &mut pass,
                    &cantos,
                    &indices,
                    &imagens,
                    &[recorte],
                    1.0,
                    tela,
                );
            }
            encoder.copy_texture_to_buffer(
                textura.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &destino,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(LADO * 4),
                        rows_per_image: None,
                    },
                },
                textura.size(),
            );
            queue.submit(Some(encoder.finish()));
            destino
                .slice(..)
                .map_async(wgpu::MapMode::Read, |r| r.expect("mapear"));
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("a GPU termina o quadro");
            let bytes = destino
                .slice(..)
                .get_mapped_range()
                .expect("faixa mapeada")
                .to_vec();
            move |x: u32, y: u32| {
                let i = ((y * LADO + x) * 4) as usize;
                [bytes[i], bytes[i + 1], bytes[i + 2]]
            }
        };

        let inteira = pintar(None);
        assert_eq!(inteira(8, 32), [200, 10, 20], "metade esquerda");
        assert_eq!(inteira(56, 32), [10, 20, 200], "metade direita");
        assert_eq!(inteira(32, 4), [255, 255, 255], "sobra em cima");
        assert_eq!(inteira(32, 60), [255, 255, 255], "sobra embaixo");

        let cortada = pintar(Some(RectF::new(0.0, 0.0, 32.0, LADO as f32)));
        assert_eq!(cortada(8, 32), [200, 10, 20]);
        assert_eq!(cortada(56, 32), [255, 255, 255], "fora do recorte");
    }

    /// Um quadro com cada tipo de mistura, devolvido em RGBA.
    fn pintar(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        oferecidos: &[wgpu::TextureFormat],
    ) -> Vec<u8> {
        let (superficie, formato) = formatos_da_superficie(oferecidos);
        let textura = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: LARGURA,
                height: ALTURA,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: superficie,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[formato],
        });
        let vista = textura.create_view(&wgpu::TextureViewDescriptor {
            format: Some(formato),
            ..Default::default()
        });

        let azul = scene::rgba(Color::from_hex("#2563EB").expect("hex"));
        let branco = scene::rgba(Color::rgb(1.0, 1.0, 1.0));
        let quad = |x, y, largura, altura, fill, shadow| scene::Quad {
            rect: RectF::new(x, y, largura, altura),
            fill,
            radius: 0.0,
            border_width: 0.0,
            border: scene::TRANSPARENT,
            shape: Shape::Rect,
            shadow,
        };
        let sem = scene::TRANSPARENT;
        let mut instances = Vec::new();
        for quad in [
            quad(0.0, 0.0, 192.0, 128.0, branco, sem),
            quad(0.0, 0.0, 32.0, 32.0, azul, sem),
            quad(
                40.0,
                0.0,
                32.0,
                32.0,
                [azul[0], azul[1], azul[2], 0.24],
                sem,
            ),
            // Só a sombra, deslocada 40 px: cai de x = 120 a 152.
            quad(80.0, 0.0, 32.0, 32.0, sem, [40.0, 0.0, 0.0, 0.5]),
            scene::Quad {
                border_width: 2.0,
                border: scene::rgba(Color::from_hex("#EA580C").expect("hex")),
                ..quad(160.0, 0.0, 24.0, 32.0, azul, sem)
            },
        ] {
            let viewport = [LARGURA as f32, ALTURA as f32, 0.0, 0.0];
            quad_instance(&quad, None, 1.0, viewport, &mut instances);
        }

        let cache = Cache::new(device);
        let mut viewport = Viewport::new(device, &cache);
        viewport.update(
            queue,
            Resolution {
                width: LARGURA,
                height: ALTURA,
            },
        );
        let mut atlas = atlas_de_texto(device, queue, &cache, formato);
        let mut texto =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);
        let mut fontes = FontSystem::new();
        let mut letra = Buffer::new(&mut fontes, Metrics::new(56.0, 64.0));
        letra.set_text(
            "H",
            &Attrs::new().family(Family::SansSerif).weight(Weight(700)),
            Shaping::Advanced,
            None,
        );
        letra.shape_until_scroll(&mut fontes, false);
        let area = |left, default_color| TextArea {
            buffer: &letra,
            left,
            top: 56.0,
            scale: 1.0,
            bounds: TextBounds::default(),
            default_color,
            custom_glyphs: &[],
        };
        texto
            .prepare(
                device,
                queue,
                &mut fontes,
                &mut atlas,
                &viewport,
                [
                    area(8.0, GlyphColor::rgb(0x25, 0x63, 0xEB)),
                    area(72.0, GlyphColor::rgba(0x25, 0x63, 0xEB, 128)),
                ],
                &mut SwashCache::new(),
            )
            .expect("texto");

        let pipeline = pipeline_dos_quads(device, formato);
        let (corners, indices) = malha_do_quad(device);
        let destino = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(LARGURA * ALTURA * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let fundo = Color::from_hex("#EDF1F4").expect("hex");
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vista,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(cor_de_limpeza(fundo)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pintar_quads(device, &mut pass, &pipeline, &corners, &indices, &instances);
            texto.render(&atlas, &viewport, &mut pass).expect("texto");
        }
        encoder.copy_texture_to_buffer(
            textura.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &destino,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(LARGURA * 4),
                    rows_per_image: None,
                },
            },
            textura.size(),
        );
        queue.submit(Some(encoder.finish()));
        destino
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("mapear"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("a GPU termina o quadro");
        destino
            .slice(..)
            .get_mapped_range()
            .expect("faixa mapeada")
            .to_vec()
    }
}
