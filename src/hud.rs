use crate::audio::AudioVolume;
use crate::font;
use crate::texture::{TextureFilterMode, TextureResolution};
use bytemuck::{Pod, Zeroable};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntiAliasingMode {
    Off,
    Samples2,
    Samples4Rgss,
}

impl AntiAliasingMode {
    pub fn samples_f32(&self) -> f32 {
        match self {
            AntiAliasingMode::Off => 1.0,
            AntiAliasingMode::Samples2 => 2.0,
            AntiAliasingMode::Samples4Rgss => 4.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            AntiAliasingMode::Off => "OFF (1x)",
            AntiAliasingMode::Samples2 => "2x AA",
            AntiAliasingMode::Samples4Rgss => "4x RGSS AA",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            AntiAliasingMode::Samples4Rgss => AntiAliasingMode::Samples2,
            AntiAliasingMode::Samples2 => AntiAliasingMode::Off,
            AntiAliasingMode::Off => AntiAliasingMode::Samples4Rgss,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PomMode {
    Off,
    Medium,
    High,
    Ultra,
}

impl PomMode {
    pub fn as_f32(&self) -> f32 {
        match self {
            PomMode::Off => 0.0,
            PomMode::Medium => 1.0,
            PomMode::High => 2.0,
            PomMode::Ultra => 3.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PomMode::Off => "OFF",
            PomMode::Medium => "MED (8 STEPS)",
            PomMode::High => "HIGH (16 STEPS)",
            PomMode::Ultra => "ULTRA (28 STEPS)",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            PomMode::Ultra => PomMode::High,
            PomMode::High => PomMode::Medium,
            PomMode::Medium => PomMode::Off,
            PomMode::Off => PomMode::Ultra,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReflectionsMode {
    Off,
    SingleBounce,
    MultiBounce,
}

impl ReflectionsMode {
    pub fn as_f32(&self) -> f32 {
        match self {
            ReflectionsMode::Off => 0.0,
            ReflectionsMode::SingleBounce => 1.0,
            ReflectionsMode::MultiBounce => 3.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ReflectionsMode::Off => "OFF",
            ReflectionsMode::SingleBounce => "1 BOUNCE",
            ReflectionsMode::MultiBounce => "3 BOUNCES (MULTI)",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            ReflectionsMode::MultiBounce => ReflectionsMode::SingleBounce,
            ReflectionsMode::SingleBounce => ReflectionsMode::Off,
            ReflectionsMode::Off => ReflectionsMode::MultiBounce,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpsCap {
    Fps30,
    Fps60,
    Fps120,
    Fps144,
    Fps240,
    Unlimited,
}

impl FpsCap {
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            FpsCap::Fps30 => Some(30),
            FpsCap::Fps60 => Some(60),
            FpsCap::Fps120 => Some(120),
            FpsCap::Fps144 => Some(144),
            FpsCap::Fps240 => Some(240),
            FpsCap::Unlimited => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            FpsCap::Fps30 => "30 FPS",
            FpsCap::Fps60 => "60 FPS",
            FpsCap::Fps120 => "120 FPS",
            FpsCap::Fps144 => "144 FPS",
            FpsCap::Fps240 => "240 FPS",
            FpsCap::Unlimited => "UNLIMITED",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            FpsCap::Fps30 => FpsCap::Fps60,
            FpsCap::Fps60 => FpsCap::Fps120,
            FpsCap::Fps120 => FpsCap::Fps144,
            FpsCap::Fps144 => FpsCap::Fps240,
            FpsCap::Fps240 => FpsCap::Unlimited,
            FpsCap::Unlimited => FpsCap::Fps30,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EngineSettings {
    pub show_fps_hud: bool,
    pub vsync: bool,
    pub fps_cap: FpsCap,
    pub shadows: bool,
    pub audio_volume: AudioVolume,
    pub texture_res: TextureResolution,
    pub texture_filter: TextureFilterMode,
    pub anti_aliasing: AntiAliasingMode,
    pub pom_mode: PomMode,
    pub reflections_mode: ReflectionsMode,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            show_fps_hud: false,
            vsync: false,
            fps_cap: FpsCap::Fps60,
            shadows: true,
            audio_volume: AudioVolume::Vol75,
            texture_res: TextureResolution::Full2K,
            texture_filter: TextureFilterMode::Trilinear,
            anti_aliasing: AntiAliasingMode::Samples4Rgss,
            pom_mode: PomMode::Ultra,
            reflections_mode: ReflectionsMode::MultiBounce,
        }
    }
}

#[derive(Clone, Debug)]
pub enum LoadingStage {
    Loading {
        progress: f32,
        status: String,
    },
    Ready,
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuState {
    InGame,
    MainMenu,
    SettingsMenu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    None,
    Resume,
    OpenSettings,
    BackToMainMenu,
    ToggleFpsHud,
    ToggleVsync,
    CycleFpsCap,
    ToggleShadows,
    CycleAudioVolume,
    CycleTextureResolution,
    CycleTextureFilter,
    CycleAntiAliasing,
    CyclePomMode,
    CycleReflections,
    Quit,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct HudVertex {
    pub position: [f32; 2],
    pub tex_coords: [f32; 2],
    pub color: [f32; 4],
}

impl HudVertex {
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<HudVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: (std::mem::size_of::<[f32; 2]>() * 2) as wgpu::BufferAddress,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

pub struct FpsTracker {
    frame_times: VecDeque<f32>,
    max_history_duration: f32,
    last_stat_update: Instant,
    pub current_fps: f32,
    pub avg_fps: f32,
    pub one_percent_low: f32,
}

impl FpsTracker {
    pub fn new() -> Self {
        Self {
            frame_times: VecDeque::with_capacity(600),
            max_history_duration: 1.5,
            last_stat_update: Instant::now(),
            current_fps: 0.0,
            avg_fps: 0.0,
            one_percent_low: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32) {
        if dt <= 0.0 { return; }
        self.frame_times.push_back(dt);

        let mut total_time: f32 = self.frame_times.iter().sum();
        while total_time > self.max_history_duration && self.frame_times.len() > 10 {
            if let Some(front) = self.frame_times.pop_front() {
                total_time -= front;
            }
        }

        self.current_fps = 1.0 / dt;

        if self.last_stat_update.elapsed() >= Duration::from_millis(100) && !self.frame_times.is_empty() {
            self.last_stat_update = Instant::now();
            let count = self.frame_times.len() as f32;
            let sum_dt: f32 = self.frame_times.iter().sum();
            self.avg_fps = if sum_dt > 0.0 { count / sum_dt } else { 0.0 };

            let mut sorted: Vec<f32> = self.frame_times.iter().copied().collect();
            sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));

            let count_1pct = ((sorted.len() as f32 * 0.01).ceil() as usize).max(1).min(sorted.len());
            let sum_1pct_dt: f32 = sorted[0..count_1pct].iter().sum();
            let avg_1pct_dt = sum_1pct_dt / (count_1pct as f32);
            self.one_percent_low = if avg_1pct_dt > 0.0 { 1.0 / avg_1pct_dt } else { 0.0 };
        }
    }
}

pub struct HudRenderer {
    pub fps_tracker: FpsTracker,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    num_indices: u32,
    vertex_capacity: usize,
    index_capacity: usize,
}

fn point_in_rect(px: f32, py: f32, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    px >= rx && px <= rx + rw && py >= ry && py <= ry + rh
}

impl HudRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, surface_format: wgpu::TextureFormat) -> Self {
        let font_atlas = font::generate_font_atlas();

        let font_texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("HUD Font Texture"),
                size: wgpu::Extent3d {
                    width: font::ATLAS_WIDTH,
                    height: font::ATLAS_HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &font_atlas,
        );

        let font_view = font_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let font_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("HUD Bind Group Layout"),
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

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("HUD Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&font_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&font_sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("HUD Shader Module"),
            source: wgpu::ShaderSource::Wgsl(r#"
                struct VertexInput {
                    @location(0) position: vec2<f32>,
                    @location(1) tex_coords: vec2<f32>,
                    @location(2) color: vec4<f32>,
                };

                struct VertexOutput {
                    @builtin(position) clip_position: vec4<f32>,
                    @location(0) tex_coords: vec2<f32>,
                    @location(1) color: vec4<f32>,
                };

                @vertex
                fn vs_main(in: VertexInput) -> VertexOutput {
                    var out: VertexOutput;
                    out.clip_position = vec4<f32>(in.position, 0.0, 1.0);
                    out.tex_coords = in.tex_coords;
                    out.color = in.color;
                    return out;
                }

                @group(0) @binding(0) var t_font: texture_2d<f32>;
                @group(0) @binding(1) var s_font: sampler;

                @fragment
                fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
                    if (in.tex_coords.x < 0.0) {
                        return in.color;
                    }
                    let alpha = textureSample(t_font, s_font, in.tex_coords).r;
                    return vec4<f32>(in.color.rgb, in.color.a * alpha);
                }
            "#.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("HUD Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("HUD Render Pipeline"),
            layout: Some(&pipeline_layout),
            multiview_mask: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(HudVertex::desc())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
        });

        let initial_vert_cap = 4096;
        let initial_idx_cap = 8192;

        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HUD Vertex Buffer"),
            size: (initial_vert_cap * std::mem::size_of::<HudVertex>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HUD Index Buffer"),
            size: (initial_idx_cap * std::mem::size_of::<u16>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            fps_tracker: FpsTracker::new(),
            pipeline,
            bind_group,
            vertex_buffer,
            index_buffer,
            num_indices: 0,
            vertex_capacity: initial_vert_cap,
            index_capacity: initial_idx_cap,
        }
    }

    pub fn handle_click(
        &self,
        mouse_x: f32,
        mouse_y: f32,
        width: f32,
        height: f32,
        menu_state: MenuState,
    ) -> MenuAction {
        let cx = width / 2.0;
        let cy = height / 2.0;

        match menu_state {
            MenuState::InGame => MenuAction::None,
            MenuState::MainMenu => {
                let card_h = 300.0;
                let card_y = cy - card_h / 2.0;
                let btn_x = cx - 130.0;
                let btn_w = 260.0;
                let btn_h = 44.0;

                let resume_y = card_y + 85.0;
                let settings_y = card_y + 145.0;
                let quit_y = card_y + 205.0;

                if point_in_rect(mouse_x, mouse_y, btn_x, resume_y, btn_w, btn_h) {
                    MenuAction::Resume
                } else if point_in_rect(mouse_x, mouse_y, btn_x, settings_y, btn_w, btn_h) {
                    MenuAction::OpenSettings
                } else if point_in_rect(mouse_x, mouse_y, btn_x, quit_y, btn_w, btn_h) {
                    MenuAction::Quit
                } else {
                    MenuAction::None
                }
            }
            MenuState::SettingsMenu => {
                let card_h = 560.0;
                let card_y = cy - card_h / 2.0;

                let btn_right_x = cx + 15.0;
                let btn_right_w = 210.0;
                let btn_right_h = 30.0;

                let start_row_y = card_y + 60.0;
                let row_spacing = 38.0;

                let row_actions = [
                    MenuAction::ToggleFpsHud,
                    MenuAction::ToggleVsync,
                    MenuAction::CycleFpsCap,
                    MenuAction::ToggleShadows,
                    MenuAction::CycleAudioVolume,
                    MenuAction::CycleTextureResolution,
                    MenuAction::CycleTextureFilter,
                    MenuAction::CycleAntiAliasing,
                    MenuAction::CyclePomMode,
                    MenuAction::CycleReflections,
                ];

                for (i, action) in row_actions.iter().enumerate() {
                    let ry = start_row_y + (i as f32) * row_spacing;
                    if point_in_rect(mouse_x, mouse_y, btn_right_x, ry, btn_right_w, btn_right_h) {
                        return *action;
                    }
                }

                let back_x = cx - 130.0;
                let back_y = card_y + card_h - 60.0;
                let back_w = 260.0;
                let back_h = 42.0;

                if point_in_rect(mouse_x, mouse_y, back_x, back_y, back_w, back_h) {
                    MenuAction::BackToMainMenu
                } else {
                    MenuAction::None
                }
            }
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        width: f32,
        height: f32,
        settings: EngineSettings,
        menu_state: MenuState,
        loading_stage: &LoadingStage,
        cursor_pos: (f32, f32),
        queue: &wgpu::Queue,
        device: &wgpu::Device,
    ) {
        self.fps_tracker.update(dt);

        let mut vertices: Vec<HudVertex> = Vec::with_capacity(1024);
        let mut indices: Vec<u16> = Vec::with_capacity(2048);

        if width <= 0.0 || height <= 0.0 {
            self.num_indices = 0;
            return;
        }

        let to_ndc = |px: f32, py: f32| -> [f32; 2] {
            [
                (px / width) * 2.0 - 1.0,
                1.0 - (py / height) * 2.0,
            ]
        };

        let add_quad = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, x: f32, y: f32, w: f32, h: f32, uv_min: [f32; 2], uv_max: [f32; 2], color: [f32; 4]| {
            let start_idx = verts.len() as u16;
            let p0 = to_ndc(x, y);
            let p1 = to_ndc(x + w, y);
            let p2 = to_ndc(x + w, y + h);
            let p3 = to_ndc(x, y + h);

            verts.push(HudVertex { position: p0, tex_coords: uv_min, color });
            verts.push(HudVertex { position: p1, tex_coords: [uv_max[0], uv_min[1]], color });
            verts.push(HudVertex { position: p2, tex_coords: uv_max, color });
            verts.push(HudVertex { position: p3, tex_coords: [uv_min[0], uv_max[1]], color });

            idxs.push(start_idx + 0);
            idxs.push(start_idx + 1);
            idxs.push(start_idx + 2);
            idxs.push(start_idx + 0);
            idxs.push(start_idx + 2);
            idxs.push(start_idx + 3);
        };

        let add_solid_rect = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]| {
            add_quad(verts, idxs, x, y, w, h, [-1.0, -1.0], [-1.0, -1.0], color);
        };

        let add_bordered_rect = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, x: f32, y: f32, w: f32, h: f32, bg_color: [f32; 4], border_color: [f32; 4], border_thick: f32| {
            add_solid_rect(verts, idxs, x, y, w, h, bg_color);
            add_solid_rect(verts, idxs, x, y, w, border_thick, border_color);
            add_solid_rect(verts, idxs, x, y + h - border_thick, w, border_thick, border_color);
            add_solid_rect(verts, idxs, x, y, border_thick, h, border_color);
            add_solid_rect(verts, idxs, x + w - border_thick, y, border_thick, h, border_color);
        };

        let add_text = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, text: &str, mut start_x: f32, start_y: f32, scale: f32, color: [f32; 4]| {
            let char_w = 8.0 * scale;
            let char_h = 8.0 * scale;

            for ch in text.chars() {
                let code = (ch as usize).min(127);
                let col = (code % font::ATLAS_COLS) as f32;
                let row = (code / font::ATLAS_COLS) as f32;

                let u0 = col / (font::ATLAS_COLS as f32);
                let u1 = (col + 1.0) / (font::ATLAS_COLS as f32);
                let v0 = row / (font::ATLAS_ROWS as f32);
                let v1 = (row + 1.0) / (font::ATLAS_ROWS as f32);

                add_quad(verts, idxs, start_x, start_y, char_w, char_h, [u0, v0], [u1, v1], color);
                start_x += char_w;
            }
        };

        let add_centered_text = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, text: &str, x: f32, y: f32, w: f32, h: f32, scale: f32, color: [f32; 4]| {
            let char_w = 8.0 * scale;
            let char_h = 8.0 * scale;
            let text_w = text.len() as f32 * char_w;
            let tx = x + (w - text_w) / 2.0;
            let ty = y + (h - char_h) / 2.0;
            add_text(verts, idxs, text, tx, ty, scale, color);
        };

        let cx = width / 2.0;
        let cy = height / 2.0;
        let (mx, my) = cursor_pos;

        // ==========================================
        // 1. LOADING SCREEN / ASSET ERROR SCREEN
        // ==========================================
        match loading_stage {
            LoadingStage::Loading { progress, status } => {
                add_solid_rect(&mut vertices, &mut indices, 0.0, 0.0, width, height, [0.02, 0.03, 0.05, 1.0]);

                let card_w = 560.0f32.min(width - 40.0);
                let card_h = 240.0;
                let card_x = cx - card_w / 2.0;
                let card_y = cy - card_h / 2.0;

                add_bordered_rect(
                    &mut vertices,
                    &mut indices,
                    card_x,
                    card_y,
                    card_w,
                    card_h,
                    [0.05, 0.07, 0.11, 0.95],
                    [0.0, 0.85, 1.0, 0.8],
                    2.0,
                );

                add_centered_text(&mut vertices, &mut indices, "ORYON ENGINE", card_x, card_y + 24.0, card_w, 20.0, 2.2, [0.2, 0.9, 1.0, 1.0]);
                add_centered_text(&mut vertices, &mut indices, "STREAMING 2K PBR TEXTURE ARRAYS & AUDIO", card_x, card_y + 55.0, card_w, 14.0, 1.1, [0.6, 0.75, 0.9, 0.85]);

                let bar_x = card_x + 30.0;
                let bar_y = card_y + 95.0;
                let bar_w = card_w - 60.0;
                let bar_h = 26.0;

                add_bordered_rect(
                    &mut vertices,
                    &mut indices,
                    bar_x,
                    bar_y,
                    bar_w,
                    bar_h,
                    [0.02, 0.03, 0.05, 1.0],
                    [0.2, 0.35, 0.5, 0.8],
                    1.5,
                );

                let pct = progress.clamp(0.0, 1.0);
                let fill_w = (bar_w - 4.0) * pct;
                if fill_w > 0.0 {
                    add_solid_rect(&mut vertices, &mut indices, bar_x + 2.0, bar_y + 2.0, fill_w, bar_h - 4.0, [0.0, 0.85, 1.0, 0.9]);
                }

                let pct_str = format!("{:.0}%", pct * 100.0);
                add_centered_text(&mut vertices, &mut indices, &pct_str, bar_x, bar_y, bar_w, bar_h, 1.4, [1.0, 1.0, 1.0, 1.0]);

                add_centered_text(&mut vertices, &mut indices, status, card_x, card_y + 140.0, card_w, 16.0, 1.1, [0.75, 0.85, 0.95, 0.9]);
                add_centered_text(&mut vertices, &mut indices, "Please wait...", card_x, card_y + 175.0, card_w, 14.0, 1.0, [0.4, 0.6, 0.8, 0.7]);
            }
            LoadingStage::Error(err_msg) => {
                add_solid_rect(&mut vertices, &mut indices, 0.0, 0.0, width, height, [0.04, 0.01, 0.02, 1.0]);

                let card_w = 640.0f32.min(width - 40.0);
                let card_h = 300.0;
                let card_x = cx - card_w / 2.0;
                let card_y = cy - card_h / 2.0;

                add_bordered_rect(
                    &mut vertices,
                    &mut indices,
                    card_x,
                    card_y,
                    card_w,
                    card_h,
                    [0.10, 0.03, 0.04, 0.96],
                    [1.0, 0.25, 0.25, 0.9],
                    2.5,
                );

                add_centered_text(&mut vertices, &mut indices, "ASSET LOAD ERROR", card_x, card_y + 25.0, card_w, 20.0, 2.2, [1.0, 0.35, 0.35, 1.0]);
                add_solid_rect(&mut vertices, &mut indices, card_x + 40.0, card_y + 60.0, card_w - 80.0, 1.5, [0.8, 0.2, 0.2, 0.6]);

                add_centered_text(&mut vertices, &mut indices, "Required asset could not be found or opened:", card_x, card_y + 80.0, card_w, 16.0, 1.2, [0.9, 0.8, 0.8, 0.9]);
                add_centered_text(&mut vertices, &mut indices, err_msg, card_x, card_y + 115.0, card_w, 18.0, 1.1, [1.0, 0.9, 0.4, 1.0]);

                add_centered_text(&mut vertices, &mut indices, "Ensure 'assets/Tiles', 'assets/Gold', 'assets/Brushed_Copper',", card_x, card_y + 160.0, card_w, 14.0, 1.0, [0.8, 0.7, 0.7, 0.8]);
                add_centered_text(&mut vertices, &mut indices, "and 'assets/music.mp3' exist in the project root.", card_x, card_y + 180.0, card_w, 14.0, 1.0, [0.8, 0.7, 0.7, 0.8]);

                add_centered_text(&mut vertices, &mut indices, "Press ESC or Q to Exit.", card_x, card_y + 235.0, card_w, 18.0, 1.3, [0.6, 0.85, 1.0, 1.0]);
            }
            LoadingStage::Ready => {
                if settings.show_fps_hud {
                    let hud_x = 16.0;
                    let hud_y = 16.0;
                    let hud_w = 240.0;
                    let hud_h = 110.0;

                    add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, hud_w, hud_h, [0.03, 0.05, 0.08, 0.85]);
                    add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, hud_w, 2.5, [0.0, 0.85, 1.0, 1.0]);
                    add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, 1.0, hud_h, [0.15, 0.25, 0.35, 0.8]);
                    add_solid_rect(&mut vertices, &mut indices, hud_x + hud_w - 1.0, hud_y, 1.0, hud_h, [0.15, 0.25, 0.35, 0.8]);
                    add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y + hud_h - 1.0, hud_w, 1.0, [0.15, 0.25, 0.35, 0.8]);

                    add_text(&mut vertices, &mut indices, "ORYON ENGINE", hud_x + 12.0, hud_y + 10.0, 1.2, [0.35, 0.85, 1.0, 0.95]);
                    add_solid_rect(&mut vertices, &mut indices, hud_x + 12.0, hud_y + 24.0, hud_w - 24.0, 1.0, [0.15, 0.25, 0.35, 0.6]);

                    let text_scale = 1.7;
                    let line_spacing = 22.0;
                    let start_text_y = hud_y + 32.0;

                    let fps_str = format!("FPS:    {:.1}", self.fps_tracker.current_fps);
                    let avg_str = format!("AVG:    {:.1}", self.fps_tracker.avg_fps);
                    let low_str = format!("1% LOW: {:.1}", self.fps_tracker.one_percent_low);

                    add_text(&mut vertices, &mut indices, &fps_str, hud_x + 12.0, start_text_y, text_scale, [0.25, 0.95, 0.45, 1.0]);
                    add_text(&mut vertices, &mut indices, &avg_str, hud_x + 12.0, start_text_y + line_spacing, text_scale, [0.35, 0.85, 1.0, 1.0]);
                    add_text(&mut vertices, &mut indices, &low_str, hud_x + 12.0, start_text_y + line_spacing * 2.0, text_scale, [1.0, 0.72, 0.20, 1.0]);
                }

                if menu_state != MenuState::InGame {
                    add_solid_rect(&mut vertices, &mut indices, 0.0, 0.0, width, height, [0.01, 0.02, 0.05, 0.80]);

                    match menu_state {
                        MenuState::InGame => {}
                        MenuState::MainMenu => {
                            let card_w = 340.0;
                            let card_h = 300.0;
                            let card_x = cx - card_w / 2.0;
                            let card_y = cy - card_h / 2.0;

                            add_bordered_rect(&mut vertices, &mut indices, card_x, card_y, card_w, card_h, [0.04, 0.06, 0.10, 0.95], [0.0, 0.85, 1.0, 0.9], 2.0);
                            add_centered_text(&mut vertices, &mut indices, "ORYON ENGINE", card_x, card_y + 20.0, card_w, 20.0, 2.0, [0.2, 0.9, 1.0, 1.0]);
                            add_centered_text(&mut vertices, &mut indices, "PAUSED", card_x, card_y + 45.0, card_w, 14.0, 1.2, [0.7, 0.8, 0.9, 0.8]);

                            let btn_w = 260.0;
                            let btn_h = 44.0;
                            let btn_x = cx - btn_w / 2.0;

                            let draw_button = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, text: &str, bx: f32, by: f32| {
                                let hovered = point_in_rect(mx, my, bx, by, btn_w, btn_h);
                                let bg = if hovered { [0.0, 0.55, 0.85, 0.95] } else { [0.08, 0.14, 0.22, 0.9] };
                                let border = if hovered { [0.4, 0.9, 1.0, 1.0] } else { [0.2, 0.4, 0.6, 0.7] };
                                add_bordered_rect(verts, idxs, bx, by, btn_w, btn_h, bg, border, 1.5);
                                add_centered_text(verts, idxs, text, bx, by, btn_w, btn_h, 1.6, [1.0, 1.0, 1.0, 1.0]);
                            };

                            draw_button(&mut vertices, &mut indices, "RESUME", btn_x, card_y + 85.0);
                            draw_button(&mut vertices, &mut indices, "SETTINGS", btn_x, card_y + 145.0);
                            draw_button(&mut vertices, &mut indices, "QUIT", btn_x, card_y + 205.0);
                        }
                        MenuState::SettingsMenu => {
                            let card_w = 520.0f32.min(width - 30.0);
                            let card_h = 560.0;
                            let card_x = cx - card_w / 2.0;
                            let card_y = cy - card_h / 2.0;

                            add_bordered_rect(&mut vertices, &mut indices, card_x, card_y, card_w, card_h, [0.04, 0.06, 0.10, 0.95], [0.0, 0.85, 1.0, 0.9], 2.0);
                            add_centered_text(&mut vertices, &mut indices, "GRAPHICS & SOUND SETTINGS", card_x, card_y + 18.0, card_w, 20.0, 1.8, [0.2, 0.9, 1.0, 1.0]);

                            let start_y = card_y + 60.0;
                            let row_spacing = 38.0;
                            let label_x = card_x + 25.0;
                            let btn_w = 210.0;
                            let btn_h = 30.0;
                            let btn_x = cx + 15.0;

                            let draw_setting_row = |verts: &mut Vec<HudVertex>, idxs: &mut Vec<u16>, title: &str, val_str: &str, row_idx: usize| {
                                let ry = start_y + (row_idx as f32) * row_spacing;
                                add_text(verts, idxs, title, label_x, ry + 7.0, 1.3, [0.85, 0.9, 0.95, 1.0]);

                                let hovered = point_in_rect(mx, my, btn_x, ry, btn_w, btn_h);
                                let bg = if hovered { [0.0, 0.55, 0.85, 0.95] } else { [0.08, 0.14, 0.22, 0.9] };
                                let border = if hovered { [0.4, 0.9, 1.0, 1.0] } else { [0.2, 0.4, 0.6, 0.7] };

                                add_bordered_rect(verts, idxs, btn_x, ry, btn_w, btn_h, bg, border, 1.5);
                                add_centered_text(verts, idxs, val_str, btn_x, ry, btn_w, btn_h, 1.2, [1.0, 1.0, 1.0, 1.0]);
                            };

                            draw_setting_row(&mut vertices, &mut indices, "FPS OVERLAY", if settings.show_fps_hud { "ENABLED" } else { "DISABLED" }, 0);
                            draw_setting_row(&mut vertices, &mut indices, "VERTICAL SYNC", if settings.vsync { "ENABLED" } else { "DISABLED" }, 1);
                            draw_setting_row(&mut vertices, &mut indices, "FRAME RATE CAP", settings.fps_cap.label(), 2);
                            draw_setting_row(&mut vertices, &mut indices, "RAYTRACED SHADOWS", if settings.shadows { "SOFT (ON)" } else { "OFF" }, 3);
                            draw_setting_row(&mut vertices, &mut indices, "3D AUDIO VOLUME", settings.audio_volume.label(), 4);
                            draw_setting_row(&mut vertices, &mut indices, "TEXTURE RESOLUTION", settings.texture_res.label(), 5);
                            draw_setting_row(&mut vertices, &mut indices, "TEXTURE FILTERING", settings.texture_filter.label(), 6);
                            draw_setting_row(&mut vertices, &mut indices, "ANTI-ALIASING", settings.anti_aliasing.label(), 7);
                            draw_setting_row(&mut vertices, &mut indices, "PARALLAX OCCLUSION", settings.pom_mode.label(), 8);
                            draw_setting_row(&mut vertices, &mut indices, "REFLECTIONS", settings.reflections_mode.label(), 9);

                            let back_w = 260.0;
                            let back_h = 42.0;
                            let back_x = cx - back_w / 2.0;
                            let back_y = card_y + card_h - 60.0;

                            let hovered_back = point_in_rect(mx, my, back_x, back_y, back_w, back_h);
                            let bg_back = if hovered_back { [0.0, 0.55, 0.85, 0.95] } else { [0.08, 0.14, 0.22, 0.9] };
                            let border_back = if hovered_back { [0.4, 0.9, 1.0, 1.0] } else { [0.2, 0.4, 0.6, 0.7] };
                            add_bordered_rect(&mut vertices, &mut indices, back_x, back_y, back_w, back_h, bg_back, border_back, 1.5);
                            add_centered_text(&mut vertices, &mut indices, "BACK", back_x, back_y, back_w, back_h, 1.6, [1.0, 1.0, 1.0, 1.0]);
                        }
                    }
                }
            }
        }

        self.num_indices = indices.len() as u32;
        if self.num_indices == 0 {
            return;
        }

        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len() * 2;
            self.vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("HUD Vertex Buffer Resize"),
                size: (self.vertex_capacity * std::mem::size_of::<HudVertex>()) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));

        if indices.len() > self.index_capacity {
            self.index_capacity = indices.len() * 2;
            self.index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("HUD Index Buffer Resize"),
                size: (self.index_capacity * std::mem::size_of::<u16>()) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.index_buffer, 0, bytemuck::cast_slice(&indices));
    }

    pub fn render<'rp>(&'rp self, render_pass: &mut wgpu::RenderPass<'rp>) {
        if self.num_indices > 0 {
            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..self.num_indices, 0, 0..1);
        }
    }
}
