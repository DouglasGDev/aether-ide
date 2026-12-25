//! A foto do componente Imagem: ler o arquivo, guardá-lo na placa de vídeo e pintá-lo
//! dentro da moldura, inteiro e sem deformar.

use std::collections::HashMap;

use image::{DynamicImage, ImageDecoder, ImageReader};
use wgpu::util::DeviceExt;

use crate::layout::RectF;
use crate::scene::ImagemNaCena;

/// O maior lado que vai para a placa de vídeo; acima disso a foto é reduzida antes.
const MAIOR_LADO: u32 = 2048;

const SHADER: &str = r"
@group(0) @binding(0) var foto: texture_2d<f32>;
@group(0) @binding(1) var amostra: sampler;

struct Saida {
    @builtin(position) posicao: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) metade: vec2<f32>,
    @location(3) px: vec2<f32>,
    @location(4) @interpolate(flat) recorte: vec4<f32>,
    @location(5) @interpolate(flat) raio: f32,
};

@vertex
fn vs_main(
    @location(0) canto: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) recorte: vec4<f32>,
    @location(3) extra: vec4<f32>,
) -> Saida {
    var s: Saida;
    let px = rect.xy + canto * rect.zw;
    s.posicao = vec4<f32>(px.x / extra.x * 2.0 - 1.0, 1.0 - px.y / extra.y * 2.0, 0.0, 1.0);
    s.uv = canto;
    s.metade = rect.zw * 0.5;
    s.local = canto * rect.zw - s.metade;
    s.px = px;
    s.recorte = recorte;
    s.raio = min(extra.z, min(s.metade.x, s.metade.y));
    return s;
}

@fragment
fn fs_main(e: Saida) -> @location(0) vec4<f32> {
    let cor = textureSample(foto, amostra, e.uv);
    let q = abs(e.local) - (e.metade - vec2<f32>(e.raio));
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - e.raio;
    var alfa = cor.a * clamp(0.5 - d, 0.0, 1.0);
    if (e.recorte.z >= 0.0
        && (e.px.x < e.recorte.x || e.px.y < e.recorte.y
            || e.px.x > e.recorte.x + e.recorte.z || e.px.y > e.recorte.y + e.recorte.w)) {
        alfa = 0.0;
    }
    return vec4<f32>(cor.rgb * alfa, alfa);
}
";

/// Onde a foto fica: a maior que cabe na moldura sem deformar, centrada.
pub(crate) fn encaixar(largura: u32, altura: u32, moldura: RectF) -> RectF {
    let (l, a) = (largura.max(1) as f32, altura.max(1) as f32);
    let escala = (moldura.width / l).min(moldura.height / a).max(0.0);
    let (w, h) = (l * escala, a * escala);
    RectF::new(
        moldura.x + (moldura.width - w) / 2.0,
        moldura.y + (moldura.height - h) / 2.0,
        w,
        h,
    )
}

/// Os pixels RGBA do arquivo, já do lado certo: a câmera costuma gravar deitado e anotar
/// como girar.
fn decodificar(caminho: &str) -> image::ImageResult<image::RgbaImage> {
    let mut leitor = ImageReader::open(caminho)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientacao = leitor.orientation()?;
    let mut foto = DynamicImage::from_decoder(leitor)?;
    foto.apply_orientation(orientacao);
    if foto.width().max(foto.height()) > MAIOR_LADO {
        foto = foto.thumbnail(MAIOR_LADO, MAIOR_LADO);
    }
    Ok(foto.into_rgba8())
}

struct Carregada {
    ligacao: wgpu::BindGroup,
    largura: u32,
    altura: u32,
}

pub(crate) struct PintorDeImagens {
    pipeline: wgpu::RenderPipeline,
    formato_da_ligacao: wgpu::BindGroupLayout,
    amostra: wgpu::Sampler,
    /// Por caminho; `None` é o arquivo que não abriu, para não tentar a cada quadro.
    carregadas: HashMap<String, Option<Carregada>>,
}

impl PintorDeImagens {
    pub(crate) fn novo(device: &wgpu::Device, formato: wgpu::TextureFormat) -> Self {
        let formato_da_ligacao =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("imagem"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("imagem"),
            bind_group_layouts: &[Some(&formato_da_ligacao)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagem"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let atributo = |offset, shader_location| wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset,
            shader_location,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("imagem"),
            layout: Some(&layout),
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
                        array_stride: 48,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[atributo(0, 1), atributo(16, 2), atributo(32, 3)],
                    }),
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: formato,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let amostra = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("imagem"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            formato_da_ligacao,
            amostra,
            carregadas: HashMap::new(),
        }
    }

    /// Lê o que a tela mostra e ainda não foi lido, e larga o que saiu dela.
    pub(crate) fn preparar(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        imagens: &[ImagemNaCena],
    ) {
        self.carregadas
            .retain(|caminho, _| imagens.iter().any(|i| &i.caminho == caminho));
        for imagem in imagens {
            if self.carregadas.contains_key(&imagem.caminho) {
                continue;
            }
            let carregada = match decodificar(&imagem.caminho) {
                Ok(foto) => Some(self.enviar(device, queue, &foto)),
                Err(erro) => {
                    eprintln!("aether-runtime: imagem {}: {erro}", imagem.caminho);
                    None
                }
            };
            self.carregadas.insert(imagem.caminho.clone(), carregada);
        }
    }

    fn enviar(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        foto: &image::RgbaImage,
    ) -> Carregada {
        let (largura, altura) = foto.dimensions();
        // Sem `Srgb`, como o alvo: os valores do arquivo vão direto para a tela.
        let textura = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("imagem"),
                size: wgpu::Extent3d {
                    width: largura,
                    height: altura,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            foto.as_raw(),
        );
        let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
        let ligacao = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("imagem"),
            layout: &self.formato_da_ligacao,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&vista),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.amostra),
                },
            ],
        });
        Carregada {
            ligacao,
            largura,
            altura,
        }
    }

    /// Pinta as fotos da cena. `cantos` e `indices` são a malha dos quads.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pintar(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        cantos: &wgpu::Buffer,
        indices: &wgpu::Buffer,
        imagens: &[ImagemNaCena],
        recortes: &[Option<RectF>],
        escala: f32,
        tela: (f32, f32),
    ) {
        for (imagem, recorte) in imagens.iter().zip(recortes) {
            let Some(Some(carregada)) = self.carregadas.get(&imagem.caminho) else {
                continue;
            };
            let r = encaixar(carregada.largura, carregada.altura, imagem.rect);
            let c = recorte.map_or([0.0, 0.0, -1.0, -1.0], |c| {
                [
                    c.x * escala,
                    c.y * escala,
                    c.width * escala,
                    c.height * escala,
                ]
            });
            let dados: Vec<u8> = [
                r.x * escala,
                r.y * escala,
                r.width * escala,
                r.height * escala,
                c[0],
                c[1],
                c[2],
                c[3],
                tela.0,
                tela.1,
                imagem.raio * escala,
                0.0,
            ]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
            let instancia = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("imagem"),
                contents: &dados,
                usage: wgpu::BufferUsages::VERTEX,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &carregada.ligacao, &[]);
            pass.set_vertex_buffer(0, cantos.slice(..));
            pass.set_vertex_buffer(1, instancia.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..6, 0, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foto_cabe_inteira_sem_deformar() {
        let moldura = RectF::new(10.0, 20.0, 200.0, 100.0);
        // Em pé numa moldura deitada: sobra dos lados.
        assert_eq!(
            encaixar(300, 600, moldura),
            RectF::new(85.0, 20.0, 50.0, 100.0)
        );
        // Mais larga que a moldura: sobra em cima e embaixo.
        assert_eq!(
            encaixar(400, 100, moldura),
            RectF::new(10.0, 45.0, 200.0, 50.0)
        );
    }

    #[test]
    fn o_arquivo_vira_pixels_e_o_que_nao_abre_da_erro() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("foto.png");
        image::RgbaImage::from_pixel(3000, 1000, image::Rgba([10, 20, 30, 255]))
            .save(&caminho)
            .unwrap();
        let foto = decodificar(caminho.to_str().unwrap()).unwrap();
        assert_eq!(foto.width(), MAIOR_LADO, "grande demais é reduzida");
        assert_eq!(foto.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert!(decodificar("nao-existe.png").is_err());
    }
}
