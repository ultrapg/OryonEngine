use image::{imageops::FilterType, DynamicImage, GenericImageView};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureFilterMode {
    Trilinear,
    Bilinear,
    Nearest,
}

impl TextureFilterMode {
    pub fn label(&self) -> &'static str {
        match self {
            TextureFilterMode::Trilinear => "TRILINEAR",
            TextureFilterMode::Bilinear => "BILINEAR",
            TextureFilterMode::Nearest => "NEAREST / POINT",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            TextureFilterMode::Trilinear => TextureFilterMode::Bilinear,
            TextureFilterMode::Bilinear => TextureFilterMode::Nearest,
            TextureFilterMode::Nearest => TextureFilterMode::Trilinear,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureResolution {
    Full2K,
    Half1K,
    Quarter512,
    Eighth256,
}

impl TextureResolution {
    pub fn lod_bias(&self) -> f32 {
        match self {
            TextureResolution::Full2K => 0.0,
            TextureResolution::Half1K => 1.0,
            TextureResolution::Quarter512 => 2.0,
            TextureResolution::Eighth256 => 3.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            TextureResolution::Full2K => "2048 x 2048 (2K)",
            TextureResolution::Half1K => "1024 x 1024 (1K)",
            TextureResolution::Quarter512 => "512 x 512 (Q)",
            TextureResolution::Eighth256 => "256 x 256 (Low)",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            TextureResolution::Full2K => TextureResolution::Half1K,
            TextureResolution::Half1K => TextureResolution::Quarter512,
            TextureResolution::Quarter512 => TextureResolution::Eighth256,
            TextureResolution::Eighth256 => TextureResolution::Full2K,
        }
    }
}

pub struct LayerMipLevel {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub struct PbrTexturesData {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub mip_count: u32,
    pub albedo_mips: Vec<Vec<LayerMipLevel>>, // [layer][level]
    pub normal_mips: Vec<Vec<LayerMipLevel>>,
    pub orm_mips: Vec<Vec<LayerMipLevel>>,
}

pub struct PbrTextures {
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
    pub sampler_trilinear: wgpu::Sampler,
    pub sampler_bilinear: wgpu::Sampler,
    pub sampler_nearest: wgpu::Sampler,
    pub current_filter: TextureFilterMode,
    albedo_view: wgpu::TextureView,
    normal_view: wgpu::TextureView,
    orm_view: wgpu::TextureView,
}

fn generate_mip_chain_rgba8(base_img: &DynamicImage, mip_count: u32) -> Vec<LayerMipLevel> {
    let mut chain = Vec::with_capacity(mip_count as usize);
    let mut current = base_img.clone();
    
    for _level in 0..mip_count {
        let (w, h) = current.dimensions();
        chain.push(LayerMipLevel {
            width: w,
            height: h,
            data: current.to_rgba8().into_raw(),
        });
        if w > 1 || h > 1 {
            let next_w = (w / 2).max(1);
            let next_h = (h / 2).max(1);
            current = current.resize_exact(next_w, next_h, FilterType::Triangle);
        }
    }
    chain
}

fn generate_mip_chain_normal(base_img: &DynamicImage, mip_count: u32) -> Vec<LayerMipLevel> {
    let mut chain = Vec::with_capacity(mip_count as usize);
    let mut current = base_img.clone();
    
    for level in 0..mip_count {
        let (w, h) = current.dimensions();
        let mut rgba = current.to_rgba8();
        // Renormalize normal vectors at lower mip levels
        if level > 0 {
            for pixel in rgba.pixels_mut() {
                let nx = (pixel[0] as f32 / 255.0) * 2.0 - 1.0;
                let ny = (pixel[1] as f32 / 255.0) * 2.0 - 1.0;
                let nz = (pixel[2] as f32 / 255.0) * 2.0 - 1.0;
                let len = (nx * nx + ny * ny + nz * nz).sqrt().max(0.001);
                pixel[0] = (((nx / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
                pixel[1] = (((ny / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
                pixel[2] = (((nz / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
        chain.push(LayerMipLevel {
            width: w,
            height: h,
            data: rgba.into_raw(),
        });
        if w > 1 || h > 1 {
            let next_w = (w / 2).max(1);
            let next_h = (h / 2).max(1);
            current = current.resize_exact(next_w, next_h, FilterType::Triangle);
        }
    }
    chain
}

fn check_file_exists(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        Err(format!("Asset file not found: '{}'", path))
    } else {
        Ok(())
    }
}

/// Loads all PBR image assets with progress reporting and graceful error handling
pub fn load_pbr_assets_data(
    progress_fn: impl Fn(f32, &str),
) -> Result<PbrTexturesData, String> {
    let width = 2048u32;
    let height = 2048u32;
    let layers = 3u32;
    let mip_count = 12u32;

    let albedo_paths = [
        "assets/Tiles/Tiles138_2K-JPG_Color.jpg",
        "assets/Gold/Metal048C_2K-JPG_Color.jpg",
        "assets/Brushed_Copper/Metal058A_2K-JPG_Color.jpg",
    ];

    let normal_paths = [
        "assets/Tiles/Tiles138_2K-JPG_NormalGL.jpg",
        "assets/Gold/Metal048C_2K-JPG_NormalGL.jpg",
        "assets/Brushed_Copper/Metal058A_2K-JPG_NormalGL.jpg",
    ];

    let rough_paths = [
        "assets/Tiles/Tiles138_2K-JPG_Roughness.jpg",
        "assets/Gold/Metal048C_2K-JPG_Roughness.jpg",
        "assets/Brushed_Copper/Metal058A_2K-JPG_Roughness.jpg",
    ];

    let ao_path_tiles = "assets/Tiles/Tiles138_2K-JPG_AmbientOcclusion.jpg";
    let disp_path_tiles = "assets/Tiles/Tiles138_2K-JPG_Displacement.jpg";

    // 1. Verify existence of all asset files
    progress_fn(0.05, "Verifying asset files in assets/...");
    for p in albedo_paths.iter().chain(normal_paths.iter()).chain(rough_paths.iter()) {
        check_file_exists(p)?;
    }
    check_file_exists(ao_path_tiles)?;
    check_file_exists(disp_path_tiles)?;

    // 2. Load Albedo Maps & Generate Mips
    progress_fn(0.15, "Loading 2K Albedo Color textures (Tiles, Gold, Copper)...");
    let mut albedo_mips = Vec::new();
    for (i, path) in albedo_paths.iter().enumerate() {
        let img = image::open(path)
            .map_err(|e| format!("Failed to decode albedo texture from '{}': {}", path, e))?;
        progress_fn(0.20 + (i as f32) * 0.08, &format!("Generating mipmaps for {}", path));
        albedo_mips.push(generate_mip_chain_rgba8(&img, mip_count));
    }

    // 3. Load Normal Maps & Renormalize Mips
    progress_fn(0.45, "Loading 2K Tangent-Space NormalGL maps...");
    let mut normal_mips = Vec::new();
    for (i, path) in normal_paths.iter().enumerate() {
        let img = image::open(path)
            .map_err(|e| format!("Failed to decode normal texture from '{}': {}", path, e))?;
        progress_fn(0.50 + (i as f32) * 0.08, &format!("Renormalizing tangent vectors for {}", path));
        normal_mips.push(generate_mip_chain_normal(&img, mip_count));
    }

    // 4. Load ORM & Displacement (POM)
    progress_fn(0.72, "Packing PBR ORM (AO, Roughness, Metalness, Displacement)...");
    let ao_tiles = image::open(ao_path_tiles)
        .map_err(|e| format!("Failed to open AO map '{}': {}", ao_path_tiles, e))?
        .to_luma8();
    let disp_tiles = image::open(disp_path_tiles)
        .map_err(|e| format!("Failed to open displacement map '{}': {}", disp_path_tiles, e))?
        .to_luma8();

    let mut orm_mips = Vec::new();
    for layer in 0..layers {
        let rough_img = image::open(rough_paths[layer as usize])
            .map_err(|e| format!("Failed to open roughness map '{}': {}", rough_paths[layer as usize], e))?
            .to_luma8();

        let mut orm_rgba = image::RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let r = rough_img.get_pixel(x, y)[0];
                let (ao, metal, disp) = match layer {
                    0 => {
                        let ao_val = ao_tiles.get_pixel(x, y)[0];
                        let disp_val = disp_tiles.get_pixel(x, y)[0];
                        (ao_val, 0u8, disp_val)
                    }
                    1 => (255u8, 255u8, 128u8),
                    2 => (255u8, 255u8, 128u8),
                    _ => (255u8, 0u8, 128u8),
                };
                orm_rgba.put_pixel(x, y, image::Rgba([ao, r, metal, disp]));
            }
        }

        let dyn_orm = DynamicImage::ImageRgba8(orm_rgba);
        progress_fn(0.80 + (layer as f32) * 0.05, &format!("Generating ORM mip pyramid for layer {}", layer));
        orm_mips.push(generate_mip_chain_rgba8(&dyn_orm, mip_count));
    }

    progress_fn(0.95, "Asset preparation complete!");

    Ok(PbrTexturesData {
        width,
        height,
        layers,
        mip_count,
        albedo_mips,
        normal_mips,
        orm_mips,
    })
}

impl PbrTextures {
    /// Creates a lightweight 1x1 placeholder texture array for immediate pipeline startup
    pub fn create_placeholder(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let create_1x1_array = |color: [u8; 4], label: &'static str, format: wgpu::TextureFormat| -> wgpu::Texture {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 3,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for layer in 0..3 {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &color,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                );
            }
            tex
        };

        let albedo_tex = create_1x1_array([180, 180, 180, 255], "Placeholder Albedo", wgpu::TextureFormat::Rgba8UnormSrgb);
        let normal_tex = create_1x1_array([128, 128, 255, 255], "Placeholder Normal", wgpu::TextureFormat::Rgba8Unorm);
        let orm_tex = create_1x1_array([255, 128, 0, 128], "Placeholder ORM", wgpu::TextureFormat::Rgba8Unorm);

        let albedo_view = albedo_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let normal_view = normal_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let orm_view = orm_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let (s_tri, s_bi, s_near) = Self::create_samplers(device);
        let bind_group_layout = Self::create_layout(device);
        let bind_group = Self::create_bind_group(
            device,
            &bind_group_layout,
            &albedo_view,
            &normal_view,
            &orm_view,
            &s_tri,
        );

        Self {
            bind_group_layout,
            bind_group,
            sampler_trilinear: s_tri,
            sampler_bilinear: s_bi,
            sampler_nearest: s_near,
            current_filter: TextureFilterMode::Trilinear,
            albedo_view,
            normal_view,
            orm_view,
        }
    }

    fn create_samplers(device: &wgpu::Device) -> (wgpu::Sampler, wgpu::Sampler, wgpu::Sampler) {
        let s_tri = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Trilinear Sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let s_bi = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Bilinear Sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let s_near = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Nearest Sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        (s_tri, s_bi, s_near)
    }

    fn create_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("PBR Textures Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
    }

    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        albedo_view: &wgpu::TextureView,
        normal_view: &wgpu::TextureView,
        orm_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PBR Textures Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(albedo_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(orm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// Uploads decoded PBR texture chains to the GPU and recreates bind groups
    pub fn upload_data(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &PbrTexturesData,
    ) {
        let upload_array = |label: &'static str, mips_per_layer: &[Vec<LayerMipLevel>], format: wgpu::TextureFormat| -> (wgpu::Texture, wgpu::TextureView) {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: data.width,
                    height: data.height,
                    depth_or_array_layers: data.layers,
                },
                mip_level_count: data.mip_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });

            for (layer_idx, levels) in mips_per_layer.iter().enumerate() {
                for (level_idx, mip) in levels.iter().enumerate() {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &tex,
                            mip_level: level_idx as u32,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: 0,
                                z: layer_idx as u32,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &mip.data,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(4 * mip.width),
                            rows_per_image: Some(mip.height),
                        },
                        wgpu::Extent3d {
                            width: mip.width,
                            height: mip.height,
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }

            let view = tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });

            (tex, view)
        };

        let (_albedo_tex, albedo_view) = upload_array("PBR Albedo Array (2K Mipmapped)", &data.albedo_mips, wgpu::TextureFormat::Rgba8UnormSrgb);
        let (_normal_tex, normal_view) = upload_array("PBR Normal Array (2K Mipmapped)", &data.normal_mips, wgpu::TextureFormat::Rgba8Unorm);
        let (_orm_tex, orm_view) = upload_array("PBR ORM Array (2K Mipmapped)", &data.orm_mips, wgpu::TextureFormat::Rgba8Unorm);

        self.albedo_view = albedo_view;
        self.normal_view = normal_view;
        self.orm_view = orm_view;

        self.apply_filter(device, self.current_filter);
    }

    pub fn apply_filter(&mut self, device: &wgpu::Device, filter_mode: TextureFilterMode) {
        self.current_filter = filter_mode;
        let sampler = match filter_mode {
            TextureFilterMode::Trilinear => &self.sampler_trilinear,
            TextureFilterMode::Bilinear => &self.sampler_bilinear,
            TextureFilterMode::Nearest => &self.sampler_nearest,
        };

        self.bind_group = Self::create_bind_group(
            device,
            &self.bind_group_layout,
            &self.albedo_view,
            &self.normal_view,
            &self.orm_view,
            sampler,
        );
    }
}
