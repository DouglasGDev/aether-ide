//! A janela filha e o laço que a desenha.
//!
//! O `eframe` só sabe abrir janela solta. Trocar o pai depois não serve: o driver prende o
//! desenho do OpenGL à janela como ela nasceu, e a filha fica invisível. Aqui ela já nasce
//! filha, com as mesmas peças que o `eframe` usa por baixo.

use std::ffi::CString;
use std::num::{NonZeroIsize, NonZeroU32};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::glow::{self, HasContext};
use egui_glow::EguiGlow;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext};
use glutin::display::{Display, GetGlDisplay};
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_NCACTIVATE};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};

use super::Encaixe;
use crate::{AetherIde, SURFACE, design, egui};

/// Fora da vista até quem hospeda dizer o lugar.
const LONGE: i32 = -32_000;
/// Maior que qualquer tela: o recorte não acompanha o tamanho da janela sozinho.
const TUDO: i32 = 32_000;

/// Minimizada ou fora da vista, a janela não recebe a vez de desenhar. Passado isto o quadro
/// roda assim mesmo: é nele que a IDE atende o agente e grava.
const PACIENCIA: Duration = Duration::from_millis(150);

type Erro = Box<dyn std::error::Error>;

pub(crate) fn abrir(pai: isize, projeto: String) -> Result<(), Erro> {
    let laco = EventLoop::<Duration>::with_user_event().build()?;
    let mut casca = Casca {
        pai: NonZeroIsize::new(pai).ok_or("janela inválida")?,
        projeto,
        recado: laco.create_proxy(),
        viva: None,
        falha: None,
    };
    laco.run_app(&mut casca)?;
    casca.falha.map_or(Ok(()), Err)
}

struct Casca {
    pai: NonZeroIsize,
    projeto: String,
    recado: EventLoopProxy<Duration>,
    viva: Option<Viva>,
    falha: Option<Erro>,
}

struct Viva {
    app: Box<AetherIde>,
    egui: EguiGlow,
    gl: Arc<glow::Context>,
    quadro_gl: Surface<WindowSurface>,
    contexto: PossiblyCurrentContext,
    janela: Window,
    /// Quando desenhar de novo, se ninguém mexer antes.
    proximo: Option<Instant>,
    /// Desde quando um quadro foi pedido e não veio.
    pedido: Option<Instant>,
}

impl Casca {
    fn erguer(&self, laco: &ActiveEventLoop) -> Result<Viva, Erro> {
        let pai = RawWindowHandle::Win32(Win32WindowHandle::new(self.pai));
        let atributos = Window::default_attributes()
            .with_title("Aether IDE")
            .with_decorations(false)
            .with_position(PhysicalPosition::new(LONGE, LONGE))
            .with_inner_size(PhysicalSize::new(960, 600));
        // SAFETY: a alça é de outro processo e pode já ter morrido; nesse caso o sistema recusa
        // criar a filha e o erro sobe.
        let atributos = unsafe { atributos.with_parent_window(Some(pai)) };
        let (janela, contexto, quadro_gl, tela) = com_opengl(laco, atributos)?;
        // SAFETY: o contexto acabou de virar o atual desta thread.
        let gl = Arc::new(unsafe {
            glow::Context::from_loader_function(|nome| {
                CString::new(nome).map_or(std::ptr::null(), |nome| tela.get_proc_address(&nome))
            })
        });
        let egui = EguiGlow::new(laco, gl.clone(), None, None, true);
        let recado = egui::mutex::Mutex::new(self.recado.clone());
        egui.egui_ctx.set_request_repaint_callback(move |pedido| {
            let _ = recado.lock().send_event(pedido.delay);
        });
        design::configure(&egui.egui_ctx);
        let alca = match janela.window_handle()?.as_raw() {
            RawWindowHandle::Win32(alca) => alca.hwnd.get(),
            _ => return Err("janela inesperada".into()),
        };
        // Janela filha nunca é ativada, e o winit só entrega o foco a quem está ativa.
        // SAFETY: a janela é desta thread.
        unsafe { SendMessageW(alca as HWND, WM_NCACTIVATE, 1, 0) };
        let mut app = Box::new(AetherIde::default());
        app.encaixe = Some(Encaixe::novo(alca, egui.egui_ctx.clone()));
        app.open_any(&self.projeto);
        if app.options.espelho {
            app.ligar_celular();
        }
        let mut viva = Viva {
            app,
            egui,
            gl,
            quadro_gl,
            contexto,
            janela,
            proximo: None,
            pedido: None,
        };
        viva.pedir_quadro();
        Ok(viva)
    }
}

impl Viva {
    fn desenhar(&mut self) {
        self.proximo = None;
        self.pedido = None;
        let app = &mut self.app;
        self.egui.run(&self.janela, |ctx| app.desenhar_quadro(ctx));
        let [r, g, b, _] = SURFACE.to_normalized_gamma_f32();
        // SAFETY: o contexto é o atual desta thread desde que a janela nasceu.
        unsafe {
            self.gl.clear_color(r, g, b, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        self.egui.paint(&self.janela);
        // Um quadro perdido volta no próximo; não é motivo para derrubar o editor.
        let _ = self.quadro_gl.swap_buffers(&self.contexto);
    }

    fn pedir_quadro(&mut self) {
        self.pedido.get_or_insert_with(Instant::now);
        self.janela.request_redraw();
    }

    fn acordar_em(&self) -> Option<Instant> {
        let teimar = self.pedido.map(|desde| desde + PACIENCIA);
        match (self.proximo, teimar) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn agendar(&mut self, espera: Duration) {
        if espera.is_zero() {
            self.pedir_quadro();
            return;
        }
        if let Some(quando) = Instant::now().checked_add(espera) {
            self.proximo = Some(self.proximo.map_or(quando, |antes| antes.min(quando)));
        }
    }
}

impl ApplicationHandler<Duration> for Casca {
    fn resumed(&mut self, laco: &ActiveEventLoop) {
        if self.viva.is_some() {
            return;
        }
        match self.erguer(laco) {
            Ok(viva) => self.viva = Some(viva),
            Err(erro) => {
                self.falha = Some(erro);
                laco.exit();
            }
        }
    }

    fn window_event(&mut self, laco: &ActiveEventLoop, _: WindowId, evento: WindowEvent) {
        let Some(viva) = &mut self.viva else {
            return;
        };
        match &evento {
            // A de fora fechou e levou esta junto.
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                laco.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                viva.desenhar();
                return;
            }
            WindowEvent::Resized(tamanho) => {
                if let (Some(largura), Some(altura)) = (
                    NonZeroU32::new(tamanho.width),
                    NonZeroU32::new(tamanho.height),
                ) {
                    viva.quadro_gl.resize(&viva.contexto, largura, altura);
                }
            }
            _ => {}
        }
        if viva.egui.on_window_event(&viva.janela, &evento).repaint {
            viva.pedir_quadro();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, espera: Duration) {
        if let Some(viva) = &mut self.viva {
            viva.agendar(espera);
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, causa: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(viva)) = (causa, &mut self.viva) {
            if viva
                .pedido
                .is_some_and(|desde| desde.elapsed() >= PACIENCIA)
            {
                viva.desenhar();
            } else {
                viva.proximo = None;
                viva.pedir_quadro();
            }
        }
    }

    fn about_to_wait(&mut self, laco: &ActiveEventLoop) {
        if self
            .viva
            .as_ref()
            .is_some_and(|viva| viva.app.sair_liberado)
        {
            laco.exit();
        }
        let proximo = self.viva.as_ref().and_then(Viva::acordar_em);
        laco.set_control_flow(proximo.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(viva) = &mut self.viva {
            viva.app.encerrar_encaixe();
            viva.egui.destroy();
        }
    }
}

type ComOpengl = (
    Window,
    PossiblyCurrentContext,
    Surface<WindowSurface>,
    Display,
);

fn com_opengl(laco: &ActiveEventLoop, atributos: WindowAttributes) -> Result<ComOpengl, Erro> {
    let modelo = ConfigTemplateBuilder::new()
        .prefer_hardware_accelerated(None)
        .with_depth_size(0)
        .with_stencil_size(0)
        .with_transparency(false);
    let (janela, config) = glutin_winit::DisplayBuilder::new()
        .with_preference(glutin_winit::ApiPreference::FallbackEgl)
        .with_window_attributes(Some(atributos.clone()))
        .build(laco, modelo, |mut opcoes| {
            opcoes.next().expect("o glutin só chama com alguma opção")
        })?;
    let janela = match janela {
        Some(janela) => janela,
        None => glutin_winit::finalize_window(laco, atributos, &config)?,
    };
    let alca = janela.window_handle()?.as_raw();
    let tela = config.display();
    let comum = ContextAttributesBuilder::new().build(Some(alca));
    let gles = ContextAttributesBuilder::new()
        .with_context_api(ContextApi::Gles(None))
        .build(Some(alca));
    let (largura, altura) = janela.inner_size().into();
    let area = SurfaceAttributesBuilder::<WindowSurface>::new().build(
        alca,
        NonZeroU32::new(largura).unwrap_or(NonZeroU32::MIN),
        NonZeroU32::new(altura).unwrap_or(NonZeroU32::MIN),
    );
    // SAFETY: `alca` é da janela criada acima, que a `Viva` guarda e só solta depois da
    // superfície e do contexto (a ordem dos campos dela).
    let (contexto, quadro) = unsafe {
        let contexto = tela
            .create_context(&config, &comum)
            .or_else(|_| tela.create_context(&config, &gles))?;
        (contexto, tela.create_window_surface(&config, &area)?)
    };
    let contexto = contexto.make_current(&quadro)?;
    // Sem sincronia o desenho só fica menos liso.
    let _ = quadro.set_swap_interval(&contexto, SwapInterval::Wait(NonZeroU32::MIN));
    Ok((janela, contexto, quadro, tela))
}

/// Tira da janela os pedaços que quem hospeda desenha por cima.
pub(super) fn recortar(janela: isize, furos: &[[i32; 4]]) {
    // SAFETY: a janela é desta thread; a região passa a ser do sistema em `SetWindowRgn`, e
    // cada furo é apagado logo depois de usado.
    unsafe {
        if furos.is_empty() {
            SetWindowRgn(janela as HWND, std::ptr::null_mut(), 1);
            return;
        }
        let resto = CreateRectRgn(0, 0, TUDO, TUDO);
        for [x, y, largura, altura] in furos {
            let (direita, baixo) = (x.saturating_add(*largura), y.saturating_add(*altura));
            let furo = CreateRectRgn(*x, *y, direita, baixo);
            CombineRgn(resto, resto, furo, RGN_DIFF);
            DeleteObject(furo);
        }
        if SetWindowRgn(janela as HWND, resto, 1) == 0 {
            DeleteObject(resto);
        }
    }
}

/// O clique numa janela filha não traz o teclado junto.
pub(super) fn focar(janela: isize) {
    // SAFETY: a janela é desta thread.
    unsafe {
        SetFocus(janela as HWND);
    }
}
