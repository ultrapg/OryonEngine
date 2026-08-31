use crate::texture::PbrTextures;
use crate::camera::{Camera, CameraController, Aabb};
use crate::hud::{EngineSettings, HudRenderer, MenuAction, MenuState};
use bytemuck::{Pod, Zeroable};
use cgmath::{InnerSpace, SquareMatrix, Point3};
use wgpu::util::DeviceExt;
use winit::window::Window;
use std::sync::Arc;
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
}

impl<'a> State<'a> {
    pub async fn new(window: Arc<Window>) -> State<'a> {
        let size = window.inner_size();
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
        let default_present_mode = if supported_present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else if supported_present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if supported_present_modes.contains(&wgpu::PresentMode::AutoNoVsync) {
            wgpu::PresentMode::AutoNoVsync
        } else {
            wgpu::PresentMode::Fifo
        };
        config.present_mode = default_present_mode;
        surface.configure(&device, &config);

        let camera = Camera::new((0.0, 4.0, 16.0), cgmath::Deg(-90.0), cgmath::Deg(-10.0));
        let projection = cgmath::perspective(cgmath::Deg(45.0), config.width as f32 / config.height as f32, 0.1, 150.0);
        
        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update_view_proj(&camera, &projection);

        let camera_buffer = device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("Camera Buffer"),
                contents: bytemuck::cast_slice(&[camera_uniform]),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }
        );

        let camera_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
                }
            ],
            label: Some("camera_bind_group_layout"),
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &camera_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                }
            ],
            label: Some("camera_bind_group"),
        });

        // --- Sun Light Setup ---
        let sun_pos = Point3::new(22.0, 38.0, 22.0);
        let target = Point3::new(0.0, 0.0, 0.0);
        let light_dir = (target - sun_pos).normalize();

        let light_uniform = LightUniform {
            light_dir: [light_dir.x, light_dir.y, light_dir.z, 1.0], // w = 1.0 (shadows enabled)
            light_color: [1.0, 0.98, 0.92, 0.35],
        };

        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Light Buffer"),
            contents: bytemuck::cast_slice(&[light_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // Scene Instances
        // --- Spacious High-Tech Raytracing Exhibition Gallery ---
        // --- Spacious High-Tech Raytracing Exhibition Gallery ---
        // --- PBR Demonstration Scene ---
        let instances = vec![
            // 0. Platform (Ground - Tiles)
            Instance {
                position: cgmath::Vector3 { x: 0.0, y: 0.0, z: 0.0 },
                scale: cgmath::Vector3 { x: 30.0, y: 1.0, z: 30.0 },
                color: [1.0, 1.0, 1.0],
                metallic: 0.0,
                roughness: 0.5,
                obj_type: 0.0,
                is_glass: 0.0, // Material 0: Tiles
            },
            // 1. Gold Block
            Instance {
                position: cgmath::Vector3 { x: -5.0, y: 3.5, z: 0.0 },
                scale: cgmath::Vector3 { x: 2.5, y: 2.5, z: 2.5 },
                color: [1.0, 0.85, 0.35],
                metallic: 1.0,
                roughness: 0.2,
                obj_type: 0.0,
                is_glass: 1.0, // Material 1: Gold
            },
            // 2. Brushed Copper Block
            Instance {
                position: cgmath::Vector3 { x: 5.0, y: 3.5, z: 0.0 },
                scale: cgmath::Vector3 { x: 2.5, y: 2.5, z: 2.5 },
                color: [0.95, 0.55, 0.35],
                metallic: 1.0,
                roughness: 0.3,
                obj_type: 0.0,
                is_glass: 2.0, // Material 2: Brushed Copper
            },
        ];

        let instance_data = instances.iter().map(Instance::to_raw).collect::<Vec<_>>();
        let instance_buffer = device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("Instance Buffer"),
                contents: bytemuck::cast_slice(&instance_data),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            }
        );

        // Bind group layout for Lighting & Raytracing
        let light_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Light Bind Group Layout"),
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

        let pbr_textures = PbrTextures::load(&device, &queue);

        // --- Pipeline ---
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
                buffers: &[], // Screen-space triangle generated in vertex shader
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

        let camera_controller = CameraController::new(10.0, 0.003);
        let hud_renderer = HudRenderer::new(&device, &queue, config.format);

        Self {
            window,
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
            instances,
            instance_buffer,
            last_update: Instant::now(),
            hud_renderer,
            menu_state: MenuState::InGame,
            settings: EngineSettings::default(),
            cursor_pos: (0.0, 0.0),
            supported_present_modes,
            time: 5.0,
            pbr_textures,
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

    pub fn apply_vsync_setting(&mut self) {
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

        // Ambient gets slightly darker when sun goes down. Light color dims.
        let intensity = (sun_y / (sun_radius * 0.5)).clamp(0.0, 1.0);
        
        self.light_uniform.light_dir = [light_dir.x, light_dir.y, light_dir.z, if self.settings.shadows { 1.0 } else { 0.0 }];
        self.light_uniform.light_color = [1.0 * intensity, 0.98 * intensity, 0.92 * intensity, 0.05 + 0.3 * intensity];
        
        self.queue.write_buffer(&self.light_buffer, 0, bytemuck::cast_slice(&[self.light_uniform]));

        // Only update gameplay movement & physics when actively InGame
        if self.menu_state == MenuState::InGame {
            let colliders: Vec<Aabb> = self.instances.iter().map(|i| i.to_aabb()).collect();
            self.camera_controller.update_camera(&mut self.camera, dt, &colliders);
        }

        self.camera_uniform.update_view_proj(&self.camera, &self.projection);
        self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&[self.camera_uniform]));

        // Update HUD and Menu UI
        self.hud_renderer.update(
            dt,
            self.config.width as f32,
            self.config.height as f32,
            self.settings,
            self.menu_state,
            self.cursor_pos,
            &self.queue,
            &self.device,
        );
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
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });

            // Draw Full Screen Quad (Raytracer)
            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            render_pass.set_bind_group(1, &self.light_bind_group, &[]);
            render_pass.set_bind_group(2, &self.pbr_textures.bind_group, &[]);
            render_pass.draw(0..3, 0..1);

            // Draw 2D FPS HUD / Menu overlay
            self.hud_renderer.draw(&mut render_pass);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(surface_texture);
        false
    }
}
