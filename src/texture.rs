use image::{imageops::FilterType, DynamicImage, GenericImageView};
use std::path::Path;

pub struct PbrTextures {
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
}

fn generate_mip_chain_rgba8(base_img: &DynamicImage, mip_count: u32) -> Vec<(u32, u32, Vec<u8>)> {
    let mut chain = Vec::with_capacity(mip_count as usize);
    let mut current = base_img.clone();
    
    for _level in 0..mip_count {
        let (w, h) = current.dimensions();
        chain.push((w, h, current.to_rgba8().into_raw()));
        if w > 1 || h > 1 {
            let next_w = (w / 2).max(1);
            let next_h = (h / 2).max(1);
            current = current.resize_exact(next_w, next_h, FilterType::Lanczos3);
        }
    }
    chain
}

fn generate_mip_chain_normal(base_img: &DynamicImage, mip_count: u32) -> Vec<(u32, u32, Vec<u8>)> {
    let mut chain = Vec::with_capacity(mip_count as usize);
    let mut current = base_img.clone();
    
    for level in 0..mip_count {
        let (w, h) = current.dimensions();
        let mut rgba = current.to_rgba8();
        // Renormalize normal vectors at lower mip levels to avoid loss of specular contrast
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
        chain.push((w, h, rgba.into_raw()));
        if w > 1 || h > 1 {
            let next_w = (w / 2).max(1);
            let next_h = (h / 2).max(1);
            current = current.resize_exact(next_w, next_h, FilterType::Lanczos3);
        }
    }
    chain
}

impl PbrTextures {
    pub fn load(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let width = 2048u32;
        let height = 2048u32;
        let layers = 3u32; // 0: Tiles, 1: Gold, 2: Copper
        let mip_count = 12u32; // 2048 down to 1

        // 1. Load Albedo maps and build Mip Chain
        let albedo_paths = [
            "assets/Tiles/Tiles138_2K-JPG_Color.jpg",
            "assets/Gold/Metal048C_2K-JPG_Color.jpg",
            "assets/Brushed_Copper/Metal058A_2K-JPG_Color.jpg",
        ];

        let mut albedo_layer_chains = Vec::new();
        for path in &albedo_paths {
            let img = image::open(Path::new(path))
                .unwrap_or_else(|e| panic!("Failed to load albedo texture from {}: {:?}", path, e));
            albedo_layer_chains.push(generate_mip_chain_rgba8(&img, mip_count));
        }

        let albedo_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PBR Albedo Texture Array (Filtered Mipmapped)"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        for level in 0..mip_count {
            let (mip_w, mip_h, _) = albedo_layer_chains[0][level as usize];
            let mut combined_mip_data = Vec::with_capacity((mip_w * mip_h * 4 * layers) as usize);
            for layer in 0..layers as usize {
                combined_mip_data.extend_from_slice(&albedo_layer_chains[layer][level as usize].2);
            }

            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &albedo_texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &combined_mip_data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * mip_w),
                    rows_per_image: Some(mip_h),
                },
                wgpu::Extent3d {
                    width: mip_w,
                    height: mip_h,
                    depth_or_array_layers: layers,
                },
            );
        }

        // 2. Load Normal maps and build Mip Chain
        let normal_paths = [
            "assets/Tiles/Tiles138_2K-JPG_NormalGL.jpg",
            "assets/Gold/Metal048C_2K-JPG_NormalGL.jpg",
            "assets/Brushed_Copper/Metal058A_2K-JPG_NormalGL.jpg",
        ];

        let mut normal_layer_chains = Vec::new();
        for path in &normal_paths {
            let img = image::open(Path::new(path))
                .unwrap_or_else(|e| panic!("Failed to load normal texture from {}: {:?}", path, e));
            normal_layer_chains.push(generate_mip_chain_normal(&img, mip_count));
        }

        let normal_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PBR Normal Texture Array (Filtered Mipmapped)"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        for level in 0..mip_count {
            let (mip_w, mip_h, _) = normal_layer_chains[0][level as usize];
            let mut combined_mip_data = Vec::with_capacity((mip_w * mip_h * 4 * layers) as usize);
            for layer in 0..layers as usize {
                combined_mip_data.extend_from_slice(&normal_layer_chains[layer][level as usize].2);
            }

            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &normal_texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &combined_mip_data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * mip_w),
                    rows_per_image: Some(mip_h),
                },
                wgpu::Extent3d {
                    width: mip_w,
                    height: mip_h,
                    depth_or_array_layers: layers,
                },
            );
        }

        // 3. Load ORM (AO = R, Roughness = G, Metalness = B) and build Mip Chain
        let orm_files = [
            (
                Some("assets/Tiles/Tiles138_2K-JPG_AmbientOcclusion.jpg"),
                "assets/Tiles/Tiles138_2K-JPG_Roughness.jpg",
                None, // Tiles metalness is 0.0
                Some("assets/Tiles/Tiles138_2K-JPG_Displacement.jpg"), // Height / Displacement
            ),
            (
                None,
                "assets/Gold/Metal048C_2K-JPG_Roughness.jpg",
                Some("assets/Gold/Metal048C_2K-JPG_Metalness.jpg"),
                None,
            ),
            (
                None,
                "assets/Brushed_Copper/Metal058A_2K-JPG_Roughness.jpg",
                Some("assets/Brushed_Copper/Metal058A_2K-JPG_Metalness.jpg"),
                None,
            ),
        ];

        let mut orm_layer_chains = Vec::new();
        for (ao_path, rough_path, metal_path, height_path) in &orm_files {
            let rough_img = image::open(Path::new(rough_path))
                .unwrap_or_else(|e| panic!("Failed to load roughness from {}: {:?}", rough_path, e))
                .to_luma8();

            let ao_img = ao_path.map(|p| {
                image::open(Path::new(p))
                    .unwrap_or_else(|e| panic!("Failed to load AO from {}: {:?}", p, e))
                    .to_luma8()
            });

            let metal_img = metal_path.map(|p| {
                image::open(Path::new(p))
                    .unwrap_or_else(|e| panic!("Failed to load metalness from {}: {:?}", p, e))
                    .to_luma8()
            });

            let height_img = height_path.map(|p| {
                image::open(Path::new(p))
                    .unwrap_or_else(|e| panic!("Failed to load displacement from {}: {:?}", p, e))
                    .to_luma8()
            });

            let mut orm_base = image::RgbaImage::new(width, height);
            for y in 0..height {
                for x in 0..width {
                    let ao = match &ao_img {
                        Some(img) => img.get_pixel(x, y)[0],
                        None => 255,
                    };
                    let rough = rough_img.get_pixel(x, y)[0];
                    let metal = match &metal_img {
                        Some(img) => img.get_pixel(x, y)[0],
                        None => 0, // Tiles metalness is 0.0
                    };
                    let height_val = match &height_img {
                        Some(img) => img.get_pixel(x, y)[0],
                        None => 255,
                    };
                    orm_base.put_pixel(x, y, image::Rgba([ao, rough, metal, height_val]));
                }
            }

            let dyn_orm = DynamicImage::ImageRgba8(orm_base);
            orm_layer_chains.push(generate_mip_chain_rgba8(&dyn_orm, mip_count));
        }

        let orm_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PBR ORM Texture Array (Filtered Mipmapped)"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        for level in 0..mip_count {
            let (mip_w, mip_h, _) = orm_layer_chains[0][level as usize];
            let mut combined_mip_data = Vec::with_capacity((mip_w * mip_h * 4 * layers) as usize);
            for layer in 0..layers as usize {
                combined_mip_data.extend_from_slice(&orm_layer_chains[layer][level as usize].2);
            }

            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &orm_texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &combined_mip_data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * mip_w),
                    rows_per_image: Some(mip_h),
                },
                wgpu::Extent3d {
                    width: mip_w,
                    height: mip_h,
                    depth_or_array_layers: layers,
                },
            );
        }

        let albedo_view = albedo_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("PBR Albedo View"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let normal_view = normal_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("PBR Normal View"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let orm_view = orm_texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("PBR ORM View"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("PBR High-Quality Trilinear Filtered Sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_min_clamp: 0.0,
            lod_max_clamp: mip_count as f32,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PBR Textures Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&albedo_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&orm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        Self {
            bind_group_layout,
            bind_group,
        }
    }
}
