# OryonEngine

A high-performance, real-time PBR GPU Raytracer, Raytraced 3D Spatial Audio system, and custom 3D game engine written from scratch in Rust and wgpu (Vulkan / Metal / DirectX 12).

![Rust](https://img.shields.io/badge/rust-%23000000.svg?style=for-the-badge&logo=rust&logoColor=white)
![wgpu](https://img.shields.io/badge/wgpu-Vulkan%20%7C%20Metal%20%7C%20DX12-blue?style=for-the-badge)
![Raytracing](https://img.shields.io/badge/Raytracing-Whitted%20PBR-orange?style=for-the-badge)
![License](https://img.shields.io/badge/license-CC0--1.0-green?style=for-the-badge)

---

## Features

### GPU Raytracer (src/shader.wgsl)
- **Mathematical Ray-AABB Intersections**: Pixel-perfect geometry raymarching executing entirely inside fragment shaders over full-screen quads without rasterizer vertex overhead.
- **Microfacet Cook-Torrance GGX PBR**: Physically-based rendering evaluating Fresnel-Schlick, GGX normal distribution, and Smith geometric attenuation for conductor metals and dielectrics.
- **Linear Color & Hardware sRGB Pipeline**: Albedo textures decoded automatically to linear space on sampling; PBR shading performed in linear float space; hardware-accelerated sRGB encoding applied on surface presentation.
- **Dynamic Parallax Occlusion Mapping (POM)**: Real-time displacement ray stepping with sub-layer interpolation and adjustable quality steps (Ultra 28 steps, High 16 steps, Medium 8 steps, or Off).
- **Multi-Bounce Raytraced Reflections**: Real-time secondary specular reflections allowing metallic surfaces to reflect the sky, procedural sun, and surrounding geometry with configurable bounce limits.
- **Contact-Hardened Soft Shadows**: Raytraced directional shadows with distance-based penumbra falloff.
- **Configurable Anti-Aliasing (AA)**: 4x Rotated Grid Subpixel Anti-Aliasing (RGSS AA), 2x AA, or Off (1x) with jittered subpixel ray paths.
- **Dynamic Texture LOD Bias**: Real-time texture resolution switching between 2K, 1K, 512px, and 256px.
- **Atmospheric Scattering Sky & Sun**: Multi-phase Rayleigh/Mie scattering with dynamic altitude gradients and horizon haze.
- **ACES Filmic Tone Mapping**: Industry-standard photorealistic contrast and highlight compression.

---

### Loading Screen & Graceful Error Handling (src/hud.rs, src/texture.rs)
- **Instant Window Launch**: Graphics window opens immediately (< 50ms) without blocking the main event loop.
- **Asynchronous Asset Streaming & Progress Bar**: Renders an animated live progress bar with asset status descriptions while 2K PBR materials and mipmaps stream in a background worker thread.
- **Graceful Asset Missing Screen**: Displays a clear, styled Error Screen inside the graphics window if an asset is missing or corrupted, providing clear instructions instead of panicking or crashing.

---

### Directional 3D Audio Engine (src/audio.rs)
- **Binaural 3D Spatial Panning**: Directional stereo panning computed continuously from the player's head orientation and right vectors.
- **Acoustic Distance Attenuation**: Smooth falloff model ensuring music remains spatialized without abruptly cutting off.
- **Raytraced Acoustic Line-of-Sight Occlusion**: Casts physical acoustic rays between sound emitters and the player's ears, simulating sound obstruction behind solid blocks.
- **Adjustable Audio Levels**: Real-time volume controls (100%, 75%, 50%, 25%, Mute) accessible directly from the settings menu.
- **Endless Background Soundtrack**: Seamless non-blocking decoded audio looping.

---

### Real-Time Settings & HUD (src/hud.rs)
- **FPS Controller**: Smooth WASD movement, jumping, cursor locking, and AABB sweeping terrain collision.
- **In-Game Settings Menu (`Escape`)**:
  - **Texture Resolution**: `2K (2048)`, `1K (1024)`, `512px`, `256px`
  - **Texture Filtering**: `Trilinear (Mipmapped)`, `Bilinear`, `Nearest / Point`
  - **Anti-Aliasing**: `4x RGSS AA`, `2x AA`, `Off`
  - **Parallax Occlusion (POM)**: `Ultra`, `High`, `Medium`, `Off`
  - **Raytraced Reflections**: `Multi-Bounce (3x)`, `Single Bounce (1x)`, `Off`
  - **Raytraced Soft Shadows**: `On` / `Off`
  - **3D Audio Volume**: `100%`, `75%`, `50%`, `25%`, `Muted`
  - **Vertical Sync (V-Sync)**: `Enabled` / `Disabled`
  - **Frame Rate Cap**: `30`, `60`, `120`, `144`, `240`, `Unlimited`
  - **FPS Overlay**: Real-time FPS, rolling average, and 1% low metrics.

---

## Controls

| Key / Action | Function |
| :--- | :--- |
| **W, A, S, D** | Move Forward / Left / Backward / Right |
| **Space** | Jump |
| **Mouse Move** | Look around (FPS camera) |
| **Escape** | Open / Close Main Menu & Settings (Unlocks Cursor) |
| **Left Click** | Interact with Menu Buttons |
| **Q / Esc** | Exit from Asset Error Screen |

---

## Getting Started

### Prerequisites
- [Rust](https://www.rust-lang.org/tools/install) (2024 edition or newer)
- A GPU supporting Vulkan, Metal, or DirectX 12
- Audio output device (ALSA/PulseAudio/PipeWire on Linux, WASAPI on Windows)

### Build & Run

```bash
# Clone the repository
git clone https://github.com/your-username/OryonEngine.git
cd OryonEngine

# Run in debug mode
cargo run

# Or run optimized release mode
cargo run --release
```

### Cross-Compilation

#### Linux Release (Native)
```bash
cargo build --release
# Output: target/release/OryonEngine
```

#### Windows Release (Cross-Compilation via Podman)
```bash
podman run --net=host --rm -v "$(pwd)":/app -w /app docker.io/library/rust:bookworm \
  bash -c "apt-get update && apt-get install -y gcc-mingw-w64-x86-64 && rustup target add x86_64-pc-windows-gnu && cargo build --target x86_64-pc-windows-gnu --release"
# Output: target/x86_64-pc-windows-gnu/release/OryonEngine.exe
```

---

## Project Architecture

```
OryonEngine/
├── assets/                  # 2K PBR Texture Sets & Soundtrack
│   ├── Brushed_Copper/
│   ├── Gold/
│   ├── Tiles/
│   └── music.mp3
├── src/
│   ├── audio.rs             # Directional 3D Audio & Raytraced Occlusion
│   ├── camera.rs            # FPS Camera & AABB Collision Physics
│   ├── engine.rs            # Async Asset Streaming, Swapchain & wgpu Pipeline
│   ├── font.rs              # Bitmap Font Atlas Generator
│   ├── hud.rs               # Loading Bar, Error Screen, Menu & FPS HUD
│   ├── main.rs              # Application Entry & winit Event Loop
│   ├── shader.wgsl          # Raytracer, PBR BRDF, POM, ACES Tone Mapping
│   └── texture.rs           # PBR Texture Loader, Mipmapping & Samplers
├── Cargo.toml
├── LICENSE
└── README.md
```

---

## Credits & Acknowledgements

- **PBR Textures**: Texture materials in `assets/` are provided by [ambientCG](https://ambientcg.com) under the Creative Commons CC0 1.0 Universal Public Domain Dedication (`Tiles138`, `Metal048C`, `Metal058A`).
- **Music Soundtrack**: Music by <a href="https://pixabay.com/users/paulyudin-27739282/?utm_source=link-attribution&utm_medium=referral&utm_campaign=music&utm_content=573991">Pavel Bekirov</a> from <a href="https://pixabay.com/music//?utm_source=link-attribution&utm_medium=referral&utm_campaign=music&utm_content=573991">Pixabay</a>.

---

## License

This project is dedicated to the public domain under the [Creative Commons CC0 1.0 Universal (CC0 1.0) Public Domain Dedication](LICENSE). You are free to use, modify, distribute, and build upon this work for any purpose, including commercial applications, without requiring permission or attribution.
