use crate::audio::AudioEngine;
use crate::texture::{load_pbr_assets_data, PbrTextures, PbrTexturesData};
use crate::camera::{Camera, CameraController, Aabb};
use crate::hud::{EngineSettings, HudRenderer, LoadingStage, MenuAction, MenuState};
use bytemuck::{Pod, Zeroable};
use cgmath::{InnerSpace, SquareMatrix, Point3};
use wgpu::util::DeviceExt;
use winit::window::Window;
use std::sync::Arc;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct InstanceRaw {
    min: [f32; 4],
    max: [f32; 4],
    color: [f32; 4],
    material: [f32; 4],
}

pub struct Instance {
    pub position: cgmath::Vector3<f32>,
    pub scale: cgmath::Vector3<f32>,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub obj_type: f32,
    pub is_glass: f32,
}

impl Instance {
    fn to_aabb(&self) -> Aabb {
        Aabb {
            min: cgmath::Point3::new(self.position.x - self.scale.x, self.position.y - self.scale.y, self.position.z - self.scale.z),
            max: cgmath::Point3::new(self.position.x + self.scale.x, self.position.y + self.scale.y, self.position.z + self.scale.z),
        }
    }

    fn to_raw(&self) -> InstanceRaw {
        if self.obj_type > 0.5 {
            InstanceRaw {
                min: [self.position.x, self.position.y, self.position.z, self.scale.x],
                max: [0.0; 4],
                color: [self.color[0], self.color[1], self.color[2], 1.0],
                material: [self.metallic, self.roughness, self.obj_type, self.is_glass],
            }
        } else {
            let aabb = self.to_aabb();
            InstanceRaw {
                min: [aabb.min.x, aabb.min.y, aabb.min.z, 0.0],
                max: [aabb.max.x, aabb.max.y, aabb.max.z, 0.0],
                color: [self.color[0], self.color[1], self.color[2], 1.0],
                material: [self.metallic, self.roughness, self.obj_type, self.is_glass],
            }
        }
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
}

impl CameraUniform {
    fn new() -> Self {
        Self {
            view_proj: cgmath::Matrix4::identity().into(),
            inv_view_proj: cgmath::Matrix4::identity().into(),
            camera_pos: [0.0; 4],
        }
    }
    fn update_view_proj(&mut self, camera: &Camera, projection: &cgmath::Matrix4<f32>) {
        let view_proj = projection * camera.calc_matrix();
        self.view_proj = view_proj.into();
        self.inv_view_proj = view_proj.invert().unwrap_or(cgmath::Matrix4::identity()).into();
        self.camera_pos = [camera.position.x, camera.position.y, camera.position.z, 1.0];
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Pod, Zeroable)]
pub struct LightUniform {
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    pub engine_config: [f32; 4],
    pub screen_size: [f32; 4],
}

pub enum LoadMessage {
    Progress(f32, String),
    Complete(PbrTexturesData),
    Error(String),
}

pub struct State<'a> {
    surface: wgpu::Surface<'a>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pub size: winit::dpi::PhysicalSize<u32>,
    render_pipeline: wgpu::RenderPipeline,
    pub camera: Camera,
    pub camera_controller: CameraController,
    camera_uniform: CameraUniform,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    light_uniform: LightUniform,
    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,
    projection: cgmath::Matrix4<f32>,
    window: Arc<Window>,
    instances: Vec<Instance>,
    #[allow(dead_code)]
    instance_buffer: wgpu::Buffer,
    last_update: Instant,
    pub hud_renderer: HudRenderer,
    pub menu_state: MenuState,
    pub settings: EngineSettings,
    pub cursor_pos: (f32, f32),
    supported_present_modes: Vec<wgpu::PresentMode>,
    pub time: f32,
    pbr_textures: PbrTextures,
    pub audio_engine: Option<AudioEngine>,
    pub loading_stage: LoadingStage,
    load_rx: Option<Receiver<LoadMessage>>,
}

impl<'a> State<'a> {
    pub async fn new(window: Arc<Window>) -> State<'a> {
        let mut size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            size = winit::dpi::PhysicalSize::new(1280, 720);
        }
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).unwrap();

        let adapter = instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            },
        ).await.unwrap();

        let (device, queue) = adapter.request_device(
            &wgpu::DeviceDescriptor::default(),
        ).await.unwrap();

        let surface_caps = surface.get_capabilities(&adapter);
        let supported_present_modes = surface_caps.present_modes;
        let mut config = surface.get_default_config(&adapter, size.width, size.height).unwrap();
        // Ensure we use an sRGB format so the hardware does gamma correction for us
        let srgb_format = surface_caps.formats.iter().find(|f| f.is_srgb()).copied().unwrap_or(config.format);
        config.format = srgb_format;
        config.width = size.width;
        config.height = size.height;
        let default_present_mode = if supported_present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else if supported_present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::Fifo
        };
        config.present_mode = default_present_mode;
        surface.configure(&device, &config);

        let camera = Camera::new(
            (0.0, 4.0, 16.0),
            cgmath::Deg(-90.0),
            cgmath::Deg(-8.0),
        );
        let projection = cgmath::perspective(cgmath::Deg(45.0), config.width as f32 / config.height as f32, 0.1, 150.0);

        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update_view_proj(&camera, &projection);

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera Buffer"),
            contents: bytemuck::cast_slice(&[camera_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Camera Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Camera Bind Group"),
            layout: &camera_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });

        let settings = EngineSettings::default();

        let light_uniform = LightUniform {
            light_dir: [-0.6, -0.8, -0.5, if settings.shadows { 1.0 } else { 0.0 }],
            light_color: [1.0, 0.98, 0.92, 0.35],
            engine_config: [
                settings.anti_aliasing.samples_f32(),
                settings.pom_mode.as_f32(),
                settings.reflections_mode.as_f32(),
                settings.texture_res.lod_bias(),
            ],
            screen_size: [config.width as f32, config.height as f32, 0.0, 0.0],
        };

        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Light Buffer"),
            contents: bytemuck::cast_slice(&[light_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // 3D Scene Instances (Floor platform, Gold block, Copper block)
        let instances = vec![
            // Large Platform (Tiles Material ID = 0)
            Instance {
                position: cgmath::Vector3::new(0.0, -0.5, 0.0),
                scale: cgmath::Vector3::new(24.0, 0.5, 24.0),
                color: [0.95, 0.95, 0.95],
                metallic: 0.0,
                roughness: 0.8,
                obj_type: 0.0,
                is_glass: 0.0,
            },
            // Left Solid Gold Block (Material ID = 1)
            Instance {
                position: cgmath::Vector3::new(-5.0, 3.5, 0.0),
                scale: cgmath::Vector3::new(2.5, 3.5, 2.5),
                color: [1.0, 0.78, 0.28],
                metallic: 1.0,
                roughness: 0.25,
                obj_type: 0.0,
                is_glass: 1.0,
            },
            // Right Brushed Copper Block (Material ID = 2)
            Instance {
                position: cgmath::Vector3::new(5.0, 3.5, 0.0),
                scale: cgmath::Vector3::new(2.5, 3.5, 2.5),
                color: [0.95, 0.64, 0.54],
                metallic: 1.0,
                roughness: 0.28,
                obj_type: 0.0,
                is_glass: 2.0,
            },
        ];

        let instance_raws: Vec<InstanceRaw> = instances.iter().map(|i| i.to_raw()).collect();

        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instance Buffer"),
            contents: bytemuck::cast_slice(&instance_raws),
            usage: wgpu::BufferUsages::STORAGE,
        });

        let light_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Light & Storage Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Light Bind Group"),
            layout: &light_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: light_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: instance_buffer.as_entire_binding(),
                },
            ],
        });

        // Initialize placeholder 1x1 textures immediately
        let pbr_textures = PbrTextures::create_placeholder(&device, &queue);

        // --- Render Pipeline ---
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Main Raytracer Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[
                Some(&camera_bind_group_layout),
                Some(&light_bind_group_layout),
                Some(&pbr_textures.bind_group_layout),
            ],
            immediate_size: 0,
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            multiview_mask: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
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

        let camera_controller = CameraController::new(10.0, 0.003);
        let hud_renderer = HudRenderer::new(&device, &queue, config.format);

        // Spawn Asynchronous Background Asset Loader
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let load_result = load_pbr_assets_data(move |pct, msg| {
                tx_prog.send(LoadMessage::Progress(pct * 0.95, msg.to_string())).ok();
            });

            match load_result {
                Ok(tex_data) => {
                    tx.send(LoadMessage::Complete(tex_data)).ok();
                }
                Err(err) => {
                    tx.send(LoadMessage::Error(err)).ok();
                }
            }
        });

        Self {
            surface,
            device,
            queue,
            config,
            size,
            render_pipeline,
            camera,
            camera_controller,
            camera_uniform,
            camera_buffer,
            camera_bind_group,
            light_uniform,
            light_buffer,
            light_bind_group,
            projection,
            window,
            instances,
            instance_buffer,
            last_update: Instant::now(),
            hud_renderer,
            menu_state: MenuState::InGame,
            settings,
            cursor_pos: (0.0, 0.0),
            supported_present_modes,
            time: 5.0,
            pbr_textures,
            audio_engine: None,
            loading_stage: LoadingStage::Loading {
                progress: 0.02,
                status: "Starting Oryon Engine...".to_string(),
            },
            load_rx: Some(rx),
        }
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn handle_menu_click(&mut self) -> MenuAction {
        self.hud_renderer.handle_click(
            self.cursor_pos.0,
            self.cursor_pos.1,
            self.config.width as f32,
            self.config.height as f32,
            self.menu_state,
        )
    }

    pub fn apply_vsync(&mut self) {
        let present_mode = if self.settings.vsync {
            wgpu::PresentMode::Fifo
        } else {
            if self.supported_present_modes.contains(&wgpu::PresentMode::Immediate) {
                wgpu::PresentMode::Immediate
            } else if self.supported_present_modes.contains(&wgpu::PresentMode::Mailbox) {
                wgpu::PresentMode::Mailbox
            } else if self.supported_present_modes.contains(&wgpu::PresentMode::AutoNoVsync) {
                wgpu::PresentMode::AutoNoVsync
            } else {
                wgpu::PresentMode::Fifo
            }
        };

        self.config.present_mode = present_mode;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.size = new_size;
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);

            self.projection = cgmath::perspective(cgmath::Deg(45.0), self.config.width as f32 / self.config.height as f32, 0.1, 150.0);
        }
    }

    pub fn update(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_update).as_secs_f32();
        self.last_update = now;

        // Process asynchronous asset loader channel
        if let Some(ref rx) = self.load_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    LoadMessage::Progress(pct, status) => {
                        self.loading_stage = LoadingStage::Loading { progress: pct, status };
                    }
                    LoadMessage::Complete(tex_data) => {
                        self.pbr_textures.upload_data(&self.device, &self.queue, &tex_data);
                        // Initialize audio engine on main thread
                        match AudioEngine::new("assets/music.mp3") {
                            Ok(audio) => {
                                self.audio_engine = Some(audio);
                                self.loading_stage = LoadingStage::Ready;
                            }
                            Err(err) => {
                                self.loading_stage = LoadingStage::Error(err);
                            }
                        }
                        self.load_rx = None;
                        break;
                    }
                    LoadMessage::Error(err_msg) => {
                        self.loading_stage = LoadingStage::Error(err_msg);
                        self.load_rx = None;
                        break;
                    }
                }
            }
        }

        if matches!(self.loading_stage, LoadingStage::Ready) {
            // Advance time for day/night cycle
            if self.menu_state == MenuState::InGame {
                self.time += dt * 0.2;
            }

            // Calculate moving sun position
            let sun_radius = 45.0;
            let sun_x = self.time.cos() * sun_radius;
            let sun_y = self.time.sin() * sun_radius;
            let sun_z = 25.0 * self.time.cos();
            let sun_pos = Point3::new(sun_x, sun_y, sun_z);
            
            let target = Point3::new(0.0, 0.0, 0.0);
            let light_dir = (target - sun_pos).normalize();

            let intensity = (sun_y / (sun_radius * 0.5)).clamp(0.0, 1.0);
            
            self.light_uniform.light_dir = [light_dir.x, light_dir.y, light_dir.z, if self.settings.shadows { 1.0 } else { 0.0 }];
            self.light_uniform.light_color = [1.0 * intensity, 0.98 * intensity, 0.92 * intensity, 0.05 + 0.3 * intensity];
            self.light_uniform.engine_config = [
                self.settings.anti_aliasing.samples_f32(),
                self.settings.pom_mode.as_f32(),
                self.settings.reflections_mode.as_f32(),
                self.settings.texture_res.lod_bias(),
            ];
            self.light_uniform.screen_size = [self.config.width as f32, self.config.height as f32, self.time, 0.0];
            
            self.queue.write_buffer(&self.light_buffer, 0, bytemuck::cast_slice(&[self.light_uniform]));

            // Only update gameplay movement & physics when actively InGame
            if self.menu_state == MenuState::InGame {
                let colliders: Vec<Aabb> = self.instances.iter().map(|i| i.to_aabb()).collect();
                self.camera_controller.update_camera(&mut self.camera, dt, &colliders);
            }

            self.camera_uniform.update_view_proj(&self.camera, &self.projection);
            self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&[self.camera_uniform]));

            // Update Raytraced 3D Directional Audio
            if let Some(ref mut audio) = self.audio_engine {
                let scene_boxes: Vec<(cgmath::Vector3<f32>, cgmath::Vector3<f32>)> = self.instances
                    .iter()
                    .map(|i| {
                        let aabb = i.to_aabb();
                        (
                            cgmath::Vector3::new(aabb.min.x, aabb.min.y, aabb.min.z),
                            cgmath::Vector3::new(aabb.max.x, aabb.max.y, aabb.max.z),
                        )
                    })
                    .collect();

                audio.update(
                    cgmath::Vector3::new(self.camera.position.x, self.camera.position.y, self.camera.position.z),
                    self.camera.forward(),
                    self.camera.right(),
                    &scene_boxes,
                    self.settings.audio_volume,
                );
            }
        }

        // Update HUD, Loading Screen, and Menus
        self.hud_renderer.update(
            dt,
            self.config.width as f32,
            self.config.height as f32,
            self.settings,
            self.menu_state,
            &self.loading_stage,
            self.cursor_pos,
            &self.queue,
            &self.device,
        );
    }

    pub fn apply_texture_filter(&mut self) {
        self.pbr_textures.apply_filter(&self.device, self.settings.texture_filter);
    }

    pub fn render(&mut self) -> bool {
        let output = self.surface.get_current_texture();
        let surface_texture = match output {
            wgpu::CurrentSurfaceTexture::Success(tex) | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => return true,
            _ => return false,
        };
        let view = surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });

        // --- Main Raytracer Pass ---
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Main Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            render_pass.set_bind_group(1, &self.light_bind_group, &[]);
            render_pass.set_bind_group(2, &self.pbr_textures.bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }

        // --- HUD / Loading / Menu Pass ---
        {
            let mut hud_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("HUD Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            self.hud_renderer.render(&mut hud_pass);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(surface_texture);
        false
    }
}
