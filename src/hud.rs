

use crate::font;
use bytemuck::{Pod, Zeroable};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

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
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            show_fps_hud: false,
            vsync: false,           // Default: VSync OFF
            fps_cap: FpsCap::Fps60, // Default: FPS Cap at 60
            shadows: true,          // Default: Shadows ON
        }
    }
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
        if dt <= 0.0 {
            return;
        }

        self.frame_times.push_back(dt);

        // Keep rolling window within max_history_duration
        let mut total_time: f32 = self.frame_times.iter().sum();
        while total_time > self.max_history_duration && self.frame_times.len() > 10 {
            if let Some(front) = self.frame_times.pop_front() {
                total_time -= front;
            }
        }

        // Instantaneous FPS
        self.current_fps = 1.0 / dt;

        // Update statistics periodically (every 100ms) for clean readability
        if self.last_stat_update.elapsed() >= Duration::from_millis(100) && !self.frame_times.is_empty() {
            self.last_stat_update = Instant::now();

            let count = self.frame_times.len() as f32;
            let sum_dt: f32 = self.frame_times.iter().sum();
            self.avg_fps = if sum_dt > 0.0 { count / sum_dt } else { 0.0 };

            // 1% Low FPS Calculation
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
            label: Some("HUD Shader"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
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
                fn vs_main(model: VertexInput) -> VertexOutput {
                    var out: VertexOutput;
                    out.clip_position = vec4<f32>(model.position, 0.0, 1.0);
                    out.tex_coords = model.tex_coords;
                    out.color = model.color;
                    return out;
                }

                @group(0) @binding(0)
                var font_texture: texture_2d<f32>;
                @group(0) @binding(1)
                var font_sampler: sampler;

                @fragment
                fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
                    if (in.tex_coords.x < 0.0) {
                        return in.color;
                    }
                    let alpha = textureSample(font_texture, font_sampler, in.tex_coords).r;
                    if (alpha < 0.05) {
                        discard;
                    }
                    return vec4<f32>(in.color.rgb, in.color.a * alpha);
                }
                "#
                .into(),
            ),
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
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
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

        let initial_vert_cap = 2048;
        let initial_idx_cap = 3072;

        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HUD Vertex Buffer"),
            size: (initial_vert_cap * std::mem::size_of::<HudVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HUD Index Buffer"),
            size: (initial_idx_cap * std::mem::size_of::<u16>()) as u64,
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
                let card_h = 390.0;
                let card_y = cy - card_h / 2.0;

                let row1_y = card_y + 76.0;
                let row2_y = card_y + 120.0;
                let row3_y = card_y + 164.0;
                let row4_y = card_y + 208.0;

                let btn_right_x = cx + 10.0;
                let btn_right_w = 150.0;
                let btn_right_h = 34.0;

                let back_x = cx - 130.0;
                let back_y = card_y + 280.0;
                let back_w = 260.0;
                let back_h = 42.0;

                if point_in_rect(mouse_x, mouse_y, btn_right_x, row1_y, btn_right_w, btn_right_h) {
                    MenuAction::ToggleFpsHud
                } else if point_in_rect(mouse_x, mouse_y, btn_right_x, row2_y, btn_right_w, btn_right_h) {
                    MenuAction::ToggleVsync
                } else if point_in_rect(mouse_x, mouse_y, btn_right_x, row3_y, btn_right_w, btn_right_h) {
                    MenuAction::CycleFpsCap
                } else if point_in_rect(mouse_x, mouse_y, btn_right_x, row4_y, btn_right_w, btn_right_h) {
                    MenuAction::ToggleShadows
                } else if point_in_rect(mouse_x, mouse_y, back_x, back_y, back_w, back_h) {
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

            verts.push(HudVertex { position: p0, tex_coords: [uv_min[0], uv_min[1]], color });
            verts.push(HudVertex { position: p1, tex_coords: [uv_max[0], uv_min[1]], color });
            verts.push(HudVertex { position: p2, tex_coords: [uv_max[0], uv_max[1]], color });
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

        // --- 1. Render in-game FPS HUD if enabled ---
        if settings.show_fps_hud {
            let hud_x = 16.0;
            let hud_y = 16.0;
            let hud_w = 230.0;
            let hud_h = 106.0;

            // Background box with border styling
            add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, hud_w, hud_h, [0.03, 0.05, 0.08, 0.85]);
            // Top accent glow line
            add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, hud_w, 2.5, [0.0, 0.85, 1.0, 1.0]);
            // Outer subtle border
            add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y, 1.0, hud_h, [0.15, 0.25, 0.35, 0.8]);
            add_solid_rect(&mut vertices, &mut indices, hud_x + hud_w - 1.0, hud_y, 1.0, hud_h, [0.15, 0.25, 0.35, 0.8]);
            add_solid_rect(&mut vertices, &mut indices, hud_x, hud_y + hud_h - 1.0, hud_w, 1.0, [0.15, 0.25, 0.35, 0.8]);

            // Title header
            add_text(&mut vertices, &mut indices, "ORYON ENGINE", hud_x + 12.0, hud_y + 10.0, 1.2, [0.35, 0.85, 1.0, 0.95]);
            // Separator line
            add_solid_rect(&mut vertices, &mut indices, hud_x + 12.0, hud_y + 24.0, hud_w - 24.0, 1.0, [0.15, 0.25, 0.35, 0.6]);

            // Metric lines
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

        // --- 2. Render Menu Overlay if in MainMenu or SettingsMenu ---
        if menu_state != MenuState::InGame {
            // Fullscreen backdrop dimming
            add_solid_rect(&mut vertices, &mut indices, 0.0, 0.0, width, height, [0.01, 0.02, 0.05, 0.75]);

            let cx = width / 2.0;
            let cy = height / 2.0;
            let (mx, my) = cursor_pos;

            match menu_state {
                MenuState::InGame => {}
                MenuState::MainMenu => {
                    let card_w = 340.0;
                    let card_h = 300.0;
                    let card_x = cx - card_w / 2.0;
                    let card_y = cy - card_h / 2.0;

                    // Main Menu Card Background
                    add_bordered_rect(&mut vertices, &mut indices, card_x, card_y, card_w, card_h, [0.04, 0.06, 0.10, 0.95], [0.15, 0.25, 0.38, 0.9], 1.5);
                    // Top Accent bar
                    add_solid_rect(&mut vertices, &mut indices, card_x, card_y, card_w, 3.0, [0.0, 0.85, 1.0, 1.0]);

                    // Card Title
                    add_centered_text(&mut vertices, &mut indices, "ORYON ENGINE", card_x, card_y + 18.0, card_w, 20.0, 1.8, [0.35, 0.85, 1.0, 1.0]);
                    add_centered_text(&mut vertices, &mut indices, "PAUSE MENU", card_x, card_y + 40.0, card_w, 14.0, 1.1, [0.5, 0.65, 0.8, 0.8]);

                    // Separator
                    add_solid_rect(&mut vertices, &mut indices, card_x + 20.0, card_y + 64.0, card_w - 40.0, 1.0, [0.18, 0.28, 0.40, 0.7]);

                    // Buttons
                    let btn_x = cx - 130.0;
                    let btn_w = 260.0;
                    let btn_h = 44.0;

                    // Button 1: RESUME
                    let resume_y = card_y + 85.0;
                    let resume_hover = point_in_rect(mx, my, btn_x, resume_y, btn_w, btn_h);
                    let (res_bg, res_border, res_txt) = if resume_hover {
                        ([0.10, 0.22, 0.35, 0.98], [0.0, 0.85, 1.0, 1.0], [0.0, 0.95, 1.0, 1.0])
                    } else {
                        ([0.06, 0.12, 0.18, 0.90], [0.18, 0.32, 0.48, 0.8], [0.85, 0.92, 1.0, 1.0])
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_x, resume_y, btn_w, btn_h, res_bg, res_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, "RESUME", btn_x, resume_y, btn_w, btn_h, 1.8, res_txt);

                    // Button 2: SETTINGS (Between Resume and Quit)
                    let settings_y = card_y + 145.0;
                    let settings_hover = point_in_rect(mx, my, btn_x, settings_y, btn_w, btn_h);
                    let (set_bg, set_border, set_txt) = if settings_hover {
                        ([0.10, 0.22, 0.35, 0.98], [0.0, 0.85, 1.0, 1.0], [0.0, 0.95, 1.0, 1.0])
                    } else {
                        ([0.06, 0.12, 0.18, 0.90], [0.18, 0.32, 0.48, 0.8], [0.85, 0.92, 1.0, 1.0])
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_x, settings_y, btn_w, btn_h, set_bg, set_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, "SETTINGS", btn_x, settings_y, btn_w, btn_h, 1.8, set_txt);

                    // Button 3: QUIT
                    let quit_y = card_y + 205.0;
                    let quit_hover = point_in_rect(mx, my, btn_x, quit_y, btn_w, btn_h);
                    let (quit_bg, quit_border, quit_txt) = if quit_hover {
                        ([0.30, 0.10, 0.14, 0.98], [1.0, 0.35, 0.40, 1.0], [1.0, 0.40, 0.45, 1.0])
                    } else {
                        ([0.15, 0.07, 0.10, 0.90], [0.45, 0.18, 0.22, 0.8], [0.95, 0.80, 0.82, 1.0])
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_x, quit_y, btn_w, btn_h, quit_bg, quit_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, "QUIT", btn_x, quit_y, btn_w, btn_h, 1.8, quit_txt);
                }

                MenuState::SettingsMenu => {
                    let card_w = 400.0;
                    let card_h = 390.0;
                    let card_x = cx - card_w / 2.0;
                    let card_y = cy - card_h / 2.0;

                    // Settings Card Background
                    add_bordered_rect(&mut vertices, &mut indices, card_x, card_y, card_w, card_h, [0.04, 0.06, 0.10, 0.95], [0.15, 0.25, 0.38, 0.9], 1.5);
                    add_solid_rect(&mut vertices, &mut indices, card_x, card_y, card_w, 3.0, [0.0, 0.85, 1.0, 1.0]);

                    // Title
                    add_centered_text(&mut vertices, &mut indices, "SETTINGS", card_x, card_y + 18.0, card_w, 20.0, 1.8, [0.35, 0.85, 1.0, 1.0]);
                    add_centered_text(&mut vertices, &mut indices, "CONFIGURATION", card_x, card_y + 38.0, card_w, 14.0, 1.1, [0.5, 0.65, 0.8, 0.8]);

                    // Separator
                    add_solid_rect(&mut vertices, &mut indices, card_x + 20.0, card_y + 60.0, card_w - 40.0, 1.0, [0.18, 0.28, 0.40, 0.7]);

                    let btn_right_x = cx + 10.0;
                    let btn_right_w = 150.0;
                    let btn_right_h = 34.0;

                    // Row 1: FPS HUD ON/OFF Toggle
                    let row1_y = card_y + 76.0;
                    add_text(&mut vertices, &mut indices, "FPS HUD:", card_x + 30.0, row1_y + 8.0, 1.6, [0.85, 0.92, 1.0, 1.0]);

                    let toggle_hud_hover = point_in_rect(mx, my, btn_right_x, row1_y, btn_right_w, btn_right_h);
                    let (tog_label, tog_bg, tog_border, tog_txt) = if settings.show_fps_hud {
                        if toggle_hud_hover {
                            ("[ ON ]", [0.12, 0.35, 0.18, 0.98], [0.3, 0.95, 0.5, 1.0], [0.4, 0.98, 0.6, 1.0])
                        } else {
                            ("[ ON ]", [0.08, 0.25, 0.12, 0.92], [0.2, 0.80, 0.4, 0.9], [0.3, 0.95, 0.5, 1.0])
                        }
                    } else {
                        if toggle_hud_hover {
                            ("[ OFF ]", [0.25, 0.12, 0.12, 0.98], [0.7, 0.30, 0.30, 1.0], [0.9, 0.60, 0.60, 1.0])
                        } else {
                            ("[ OFF ]", [0.15, 0.08, 0.08, 0.92], [0.5, 0.20, 0.20, 0.8], [0.7, 0.50, 0.50, 0.9])
                        }
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_right_x, row1_y, btn_right_w, btn_right_h, tog_bg, tog_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, tog_label, btn_right_x, row1_y, btn_right_w, btn_right_h, 1.5, tog_txt);

                    // Row 2: VSync Toggle
                    let row2_y = card_y + 120.0;
                    add_text(&mut vertices, &mut indices, "VSYNC:", card_x + 30.0, row2_y + 8.0, 1.6, [0.85, 0.92, 1.0, 1.0]);

                    let toggle_vsync_hover = point_in_rect(mx, my, btn_right_x, row2_y, btn_right_w, btn_right_h);
                    let (vsync_label, vsync_bg, vsync_border, vsync_txt) = if settings.vsync {
                        if toggle_vsync_hover {
                            ("[ ON ]", [0.12, 0.35, 0.18, 0.98], [0.3, 0.95, 0.5, 1.0], [0.4, 0.98, 0.6, 1.0])
                        } else {
                            ("[ ON ]", [0.08, 0.25, 0.12, 0.92], [0.2, 0.80, 0.4, 0.9], [0.3, 0.95, 0.5, 1.0])
                        }
                    } else {
                        if toggle_vsync_hover {
                            ("[ OFF ]", [0.25, 0.12, 0.12, 0.98], [0.7, 0.30, 0.30, 1.0], [0.9, 0.60, 0.60, 1.0])
                        } else {
                            ("[ OFF ]", [0.15, 0.08, 0.08, 0.92], [0.5, 0.20, 0.20, 0.8], [0.7, 0.50, 0.50, 0.9])
                        }
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_right_x, row2_y, btn_right_w, btn_right_h, vsync_bg, vsync_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, vsync_label, btn_right_x, row2_y, btn_right_w, btn_right_h, 1.5, vsync_txt);

                    // Row 3: FPS Cap Selector
                    let row3_y = card_y + 164.0;
                    add_text(&mut vertices, &mut indices, "FPS CAP:", card_x + 30.0, row3_y + 8.0, 1.6, [0.85, 0.92, 1.0, 1.0]);

                    let fps_cap_hover = point_in_rect(mx, my, btn_right_x, row3_y, btn_right_w, btn_right_h);
                    let (cap_bg, cap_border, cap_txt) = if fps_cap_hover {
                        ([0.10, 0.22, 0.35, 0.98], [0.0, 0.85, 1.0, 1.0], [0.0, 0.95, 1.0, 1.0])
                    } else {
                        ([0.06, 0.12, 0.18, 0.90], [0.18, 0.32, 0.48, 0.8], [0.85, 0.92, 1.0, 1.0])
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_right_x, row3_y, btn_right_w, btn_right_h, cap_bg, cap_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, settings.fps_cap.label(), btn_right_x, row3_y, btn_right_w, btn_right_h, 1.4, cap_txt);

                    // Row 4: Shadows Toggle
                    let row4_y = card_y + 208.0;
                    add_text(&mut vertices, &mut indices, "SHADOWS:", card_x + 30.0, row4_y + 8.0, 1.6, [0.85, 0.92, 1.0, 1.0]);

                    let toggle_shadow_hover = point_in_rect(mx, my, btn_right_x, row4_y, btn_right_w, btn_right_h);
                    let (shadow_label, shadow_bg, shadow_border, shadow_txt) = if settings.shadows {
                        if toggle_shadow_hover {
                            ("[ ON ]", [0.12, 0.35, 0.18, 0.98], [0.3, 0.95, 0.5, 1.0], [0.4, 0.98, 0.6, 1.0])
                        } else {
                            ("[ ON ]", [0.08, 0.25, 0.12, 0.92], [0.2, 0.80, 0.4, 0.9], [0.3, 0.95, 0.5, 1.0])
                        }
                    } else {
                        if toggle_shadow_hover {
                            ("[ OFF ]", [0.25, 0.12, 0.12, 0.98], [0.7, 0.30, 0.30, 1.0], [0.9, 0.60, 0.60, 1.0])
                        } else {
                            ("[ OFF ]", [0.15, 0.08, 0.08, 0.92], [0.5, 0.20, 0.20, 0.8], [0.7, 0.50, 0.50, 0.9])
                        }
                    };
                    add_bordered_rect(&mut vertices, &mut indices, btn_right_x, row4_y, btn_right_w, btn_right_h, shadow_bg, shadow_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, shadow_label, btn_right_x, row4_y, btn_right_w, btn_right_h, 1.5, shadow_txt);

                    // Separator before Back
                    add_solid_rect(&mut vertices, &mut indices, card_x + 20.0, card_y + 258.0, card_w - 40.0, 1.0, [0.18, 0.28, 0.40, 0.7]);

                    // Row 5: BACK button
                    let back_x = cx - 130.0;
                    let back_y = card_y + 278.0;
                    let back_w = 260.0;
                    let back_h = 42.0;

                    let back_hover = point_in_rect(mx, my, back_x, back_y, back_w, back_h);
                    let (back_bg, back_border, back_txt) = if back_hover {
                        ([0.10, 0.22, 0.35, 0.98], [0.0, 0.85, 1.0, 1.0], [0.0, 0.95, 1.0, 1.0])
                    } else {
                        ([0.06, 0.12, 0.18, 0.90], [0.18, 0.32, 0.48, 0.8], [0.85, 0.92, 1.0, 1.0])
                    };
                    add_bordered_rect(&mut vertices, &mut indices, back_x, back_y, back_w, back_h, back_bg, back_border, 1.5);
                    add_centered_text(&mut vertices, &mut indices, "BACK", back_x, back_y, back_w, back_h, 1.8, back_txt);
                }
            }
        }


        // Upload vertex & index data to GPU buffers
        self.num_indices = indices.len() as u32;

        if vertices.len() > self.vertex_capacity {
            self.vertex_capacity = vertices.len() * 2;
            self.vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("HUD Vertex Buffer"),
                size: (self.vertex_capacity * std::mem::size_of::<HudVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        if indices.len() > self.index_capacity {
            self.index_capacity = indices.len() * 2;
            self.index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("HUD Index Buffer"),
                size: (self.index_capacity * std::mem::size_of::<u16>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        if !vertices.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        if !indices.is_empty() {
            queue.write_buffer(&self.index_buffer, 0, bytemuck::cast_slice(&indices));
        }
    }

    pub fn draw<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        if self.num_indices > 0 {
            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..self.num_indices, 0, 0..1);
        }
    }
}
