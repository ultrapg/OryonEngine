# OryonEngine

A high-performance, real-time PBR GPU Raytracer and custom 3D game engine written from scratch in Rust and wgpu (Vulkan / Metal / DirectX 12).

![Rust](https://img.shields.io/badge/rust-%23000000.svg?style=for-the-badge&logo=rust&logoColor=white)
![wgpu](https://img.shields.io/badge/wgpu-Vulkan%20%7C%20Metal%20%7C%20DX12-blue?style=for-the-badge)
![Raytracing](https://img.shields.io/badge/Raytracing-Whitted%20PBR-orange?style=for-the-badge)
![License](https://img.shields.io/badge/license-CC0--1.0-green?style=for-the-badge)

---

## Features

### GPU Raytracer (src/shader.wgsl)
- **Mathematical Ray-AABB Intersections**: Pixel-perfect geometry raymarching executing entirely inside fragment shaders over full-screen quads without rasterizer vertex overhead.
- **Microfacet Cook-Torrance GGX PBR**: Physically-based rendering evaluating Fresnel-Schlick, GGX normal distribution, and Smith geometric attenuation for conductor metals and dielectrics.
- **Parallax Occlusion Mapping (POM)**: Deep displacement ray stepping with sub-layer interpolation for realistic tactile depth on tile grout seams and bevels.
- **Multi-Bounce Raytraced Reflections**: Real-time secondary specular reflections allowing metallic surfaces to reflect the sky, procedural sun, and surrounding geometry.
- **Contact-Hardened Soft Shadows**: Raytraced directional shadows with distance-based penumbra falloff.
- **4x Rotated Grid Subpixel Anti-Aliasing (RGSS AA)**: Multi-sample jittered ray casting per pixel eliminating jagged geometric edges and specular sparkling.
- **Atmospheric Scattering Sky & Sun**: Multi-phase Rayleigh/Mie scattering with dynamic altitude gradients and horizon haze.
- **ACES Filmic Tone Mapping**: Industry-standard photorealistic contrast and highlight compression.

---

### Texture Streaming & Mipmapping (src/texture.rs)
- **2K PBR Texture Arrays**: Streaming 2048x2048 texture sets for Albedo, Tangent-Space NormalGL, Ambient Occlusion, Roughness, Metalness, and Displacement:
  - **Ceramic/Stone Tiles**: `assets/Tiles/` (`Tiles138`)
  - **Gold**: `assets/Gold/` (`Metal048C`)
  - **Brushed Copper**: `assets/Brushed_Copper/` (`Metal058A`)
- **12-Level Mipmap Pyramids**: Complete 2048x2048 to 1x1 Lanczos3 downsampled mip chains with normalized tangent normals for artifact-free trilinear filtering at any distance.

---

### Gameplay, Controls & HUD (src/main.rs, src/hud.rs, src/camera.rs)
- **FPS Controller**: Smooth WASD movement, jumping, cursor locking, and AABB sweeping terrain collision.
- **Pause & Settings Menu**: Press `Escape` to toggle the pause menu, adjust V-Sync, change FPS caps (30, 60, 120, 144, 240, Unlimited), or toggle shadows and the FPS HUD.
- **Performance Profiling**: Built-in rolling FPS tracker displaying real-time FPS, frame averages, and 1% low metrics.

---

## Controls

| Key / Action | Function |
| :--- | :--- |
| **W, A, S, D** | Move Forward / Left / Backward / Right |
| **Space** | Jump |
| **Mouse Move** | Look around (FPS camera) |
| **Escape** | Open / Close Main Menu & Settings (Unlocks Cursor) |
| **Left Click** | Interact with Menu Buttons |

---

## Getting Started

### Prerequisites
- [Rust](https://www.rust-lang.org/tools/install) (2024 edition or newer)
- A GPU supporting Vulkan, Metal, or DirectX 12

### Installation & Run

```bash
# Clone the repository
git clone https://github.com/your-username/OryonEngine.git
cd OryonEngine

# Run in debug mode
cargo run

# Or build optimized release mode
cargo run --release
```

---

## Project Architecture

```
OryonEngine/
├── assets/                  # 2K PBR Texture Sets (Albedo, Normal, ORM, Displacement)
│   ├── Brushed_Copper/
│   ├── Gold/
│   └── Tiles/
├── src/
│   ├── camera.rs            # FPS Camera & AABB Collision Physics
│   ├── engine.rs            # wgpu Render Loop & Scene State
│   ├── font.rs              # Bitmap Font Atlas Generator
│   ├── hud.rs               # 2D Vector UI, Menu & FPS Tracker
│   ├── main.rs              # Application Entry & winit Event Loop
│   ├── shader.wgsl          # Raytracer, PBR BRDF, POM, ACES Tone Mapping
│   └── texture.rs           # PBR Texture Loader, Mipmapping & Samplers
├── Cargo.toml
├── LICENSE
└── README.md
```

---

## Credits & Acknowledgements

The PBR texture materials included in the `assets/` directory are provided by [ambientCG](https://ambientcg.com) and released under the Creative Commons CC0 1.0 Universal Public Domain Dedication:
- `Tiles138` by ambientCG
- `Metal048C` (Gold) by ambientCG
- `Metal058A` (Brushed Copper) by ambientCG

---

## License

This project is dedicated to the public domain under the [Creative Commons CC0 1.0 Universal (CC0 1.0) Public Domain Dedication](LICENSE). You are free to use, modify, distribute, and build upon this work for any purpose, including commercial applications, without requiring permission or attribution.
