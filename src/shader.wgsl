struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: CameraUniform;

struct LightUniform {
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
};
@group(1) @binding(0) var<uniform> light: LightUniform;

struct Box {
    min: vec4<f32>,
    max: vec4<f32>,
    color: vec4<f32>,
    material: vec4<f32>, // x: metallic, y: roughness, z: obj_type, w: mat_id (0=tiles, 1=gold, 2=copper)
};
@group(1) @binding(1) var<storage, read> boxes: array<Box>;

@group(2) @binding(0) var t_albedo: texture_2d_array<f32>;
@group(2) @binding(1) var t_normal: texture_2d_array<f32>;
@group(2) @binding(2) var t_orm: texture_2d_array<f32>;
@group(2) @binding(3) var s_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) ndc_pos: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) in_vertex_index: u32) -> VertexOutput {
    var out: VertexOutput;
    let x = f32((in_vertex_index << 1u) & 2u);
    let y = f32(in_vertex_index & 2u);
    let ndc_x = x * 2.0 - 1.0;
    let ndc_y = 1.0 - y * 2.0;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.ndc_pos = vec2<f32>(ndc_x, ndc_y);
    return out;
}

fn hash2(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

struct HitRecord {
    dist: f32,
    normal: vec3<f32>,
    color: vec3<f32>,
    mat_id: u32,
    box_min: vec3<f32>,
    box_max: vec3<f32>,
};

fn intersect_aabb(ray_origin: vec3<f32>, ray_dir: vec3<f32>, box_min: vec3<f32>, box_max: vec3<f32>) -> HitRecord {
    var hit: HitRecord; hit.dist = -1.0;
    hit.box_min = box_min; hit.box_max = box_max;
    let inv_dir = 1.0 / ray_dir;
    let t0 = (box_min - ray_origin) * inv_dir; let t1 = (box_max - ray_origin) * inv_dir;
    let tmin = min(t0, t1); let tmax = max(t0, t1);
    let tnear = max(max(tmin.x, tmin.y), tmin.z); let tfar = min(min(tmax.x, tmax.y), tmax.z);
    
    if (tnear > tfar || tfar < 0.0) { return hit; }
    
    let t = select(tfar, tnear, tnear > 0.0);
    hit.dist = t;
    let p = ray_origin + ray_dir * t;
    let c = (box_min + box_max) * 0.5; let p_local = p - c; let d = abs(box_max - box_min) * 0.5;
    let bias = 1.0001; 
    if (abs(p_local.x) > d.x / bias) { hit.normal = vec3<f32>(sign(p_local.x), 0.0, 0.0); } 
    else if (abs(p_local.y) > d.y / bias) { hit.normal = vec3<f32>(0.0, sign(p_local.y), 0.0); } 
    else { hit.normal = vec3<f32>(0.0, 0.0, sign(p_local.z)); }
    return hit;
}

fn map(ro: vec3<f32>, rd: vec3<f32>, max_dist: f32) -> HitRecord {
    var closest: HitRecord; closest.dist = max_dist;
    let num_boxes = arrayLength(&boxes);
    for (var i = 0u; i < num_boxes; i = i + 1u) {
        let box = boxes[i];
        let hit = intersect_aabb(ro, rd, box.min.xyz, box.max.xyz);
        if (hit.dist > 0.0 && hit.dist < closest.dist) {
            closest = hit;
            closest.color = box.color.rgb;
            closest.mat_id = u32(box.material.w + 0.5);
        }
    }
    if (closest.dist == max_dist) { closest.dist = -1.0; }
    return closest;
}

fn get_sky_color(ray_dir: vec3<f32>) -> vec3<f32> {
    let light_direction = normalize(light.light_dir.xyz);
    let sun_height = clamp(light_direction.y, 0.0, 1.0);
    
    let zenith_color = mix(vec3<f32>(0.02, 0.05, 0.15), vec3<f32>(0.12, 0.38, 0.85), pow(sun_height, 0.6));
    let horizon_color = mix(vec3<f32>(0.95, 0.45, 0.15), vec3<f32>(0.65, 0.80, 0.95), pow(sun_height, 0.4));
    let ground_haze = mix(vec3<f32>(0.1, 0.05, 0.02), vec3<f32>(0.35, 0.45, 0.55), sun_height);

    let altitude = clamp(ray_dir.y, 0.0, 1.0);
    var sky = mix(horizon_color, zenith_color, pow(altitude, 0.45));
    if (ray_dir.y < 0.0) {
        sky = mix(horizon_color, ground_haze, clamp(-ray_dir.y * 3.0, 0.0, 1.0));
    }

    let sun_dot = max(dot(ray_dir, light_direction), 0.0);
    let sun_disc = smoothstep(0.9992, 0.9998, sun_dot) * 35.0;
    let sun_corona = pow(sun_dot, 16.0) * 1.5;
    let sun_glare = pow(sun_dot, 6.0) * 0.6;
    let sun_color = mix(vec3<f32>(1.0, 0.5, 0.2), vec3<f32>(1.0, 0.96, 0.88), sun_height);

    let total_sun = (sun_disc + sun_corona + sun_glare) * sun_color * light.light_color.rgb;
    let sky_intensity = max(light.light_color.a, 0.12);

    return sky * sky_intensity + total_sun * sun_height;
}

const PI: f32 = 3.14159265359;
fn fresnel_schlick(cos_theta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}
fn fresnel_schlick_roughness(cos_theta: f32, F0: vec3<f32>, roughness: f32) -> vec3<f32> {
    return F0 + (max(vec3<f32>(1.0 - roughness), F0) - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}
fn distribution_ggx(N: vec3<f32>, H: vec3<f32>, roughness: f32) -> f32 {
    let a = roughness * roughness; let a2 = a * a;
    let NdotH = max(dot(N, H), 0.0); let NdotH2 = NdotH * NdotH;
    let num = a2; let denom = (NdotH2 * (a2 - 1.0) + 1.0);
    return num / (PI * denom * denom);
}
fn geometry_schlick_ggx(NdotV: f32, roughness: f32) -> f32 {
    let r = (roughness + 1.0); let k = (r * r) / 8.0;
    let num = NdotV; let denom = NdotV * (1.0 - k) + k;
    return num / denom;
}
fn geometry_smith(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, roughness: f32) -> f32 {
    let ggx2 = geometry_schlick_ggx(max(dot(N, V), 0.0), roughness);
    let ggx1 = geometry_schlick_ggx(max(dot(N, L), 0.0), roughness);
    return ggx1 * ggx2;
}

fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Parallax Occlusion Mapping (POM) for Deep Physical Tile Grooves
fn parallax_occlusion_mapping(base_uv: vec2<f32>, view_dir_tangent: vec3<f32>, height_scale: f32, mat_id: u32) -> vec2<f32> {
    let min_layers = 12.0;
    let max_layers = 28.0;
    let num_layers = mix(max_layers, min_layers, clamp(abs(view_dir_tangent.z), 0.0, 1.0));
    
    let layer_depth = 1.0 / num_layers;
    var current_layer_depth = 0.0;
    
    let p = view_dir_tangent.xy * height_scale;
    let delta_uv = p / num_layers;
    
    var current_uv = base_uv;
    var current_depth_map_val = 1.0 - textureSample(t_orm, s_sampler, current_uv, mat_id).a;
    
    for (var i = 0; i < 28; i++) {
        if (f32(i) >= num_layers || current_layer_depth >= current_depth_map_val) {
            break;
        }
        current_uv -= delta_uv;
        current_depth_map_val = 1.0 - textureSample(t_orm, s_sampler, current_uv, mat_id).a;
        current_layer_depth += layer_depth;
    }
    
    // Parallax Interpolation for smooth sub-sample precision
    let prev_uv = current_uv + delta_uv;
    let after_depth = current_depth_map_val - current_layer_depth;
    let prev_depth_map_val = 1.0 - textureSample(t_orm, s_sampler, prev_uv, mat_id).a;
    let before_depth = prev_depth_map_val - (current_layer_depth - layer_depth);
    
    let weight = after_depth / (after_depth - before_depth + 0.0001);
    return mix(current_uv, prev_uv, weight);
}

// Single Ray Radiance Evaluation Function
fn trace_ray(ray_ro: vec3<f32>, ray_rd: vec3<f32>) -> vec3<f32> {
    var ro = ray_ro;
    var rd = ray_rd;
    var final_color = vec3<f32>(0.0);
    var throughput = vec3<f32>(1.0);
    let L = normalize(light.light_dir.xyz);
    let radiance = light.light_color.rgb * 6.5;

    for (var bounce = 0; bounce < 3; bounce++) {
        let hit = map(ro, rd, 1000.0);
        
        if (hit.dist < 0.0) {
            final_color += throughput * get_sky_color(rd);
            break;
        }
        
        let hit_pos = ro + rd * hit.dist;
        var geom_N = hit.normal;
        let V = -rd;
        
        // --- 1. Compute Tangent Basis & UVs with Seamless Cube Mapping ---
        var uv = vec2<f32>(0.0);
        var T = vec3<f32>(1.0, 0.0, 0.0);
        var B = vec3<f32>(0.0, 0.0, 1.0);
        
        let b_center = (hit.box_min + hit.box_max) * 0.5;
        let b_half = (hit.box_max - hit.box_min) * 0.5;
        let local_p = hit_pos - b_center;
        
        if (hit.mat_id == 0u) {
            // Ground Platform Tiles (2x2 units per tile repeat)
            uv = hit_pos.xz * 0.25;
            T = vec3<f32>(1.0, 0.0, 0.0);
            B = vec3<f32>(0.0, 0.0, 1.0);
            
            // Tangent-space view direction for POM
            let v_tangent = vec3<f32>(dot(V, T), dot(V, B), dot(V, geom_N));
            uv = parallax_occlusion_mapping(uv, normalize(v_tangent), 0.045, 0u);
        } else {
            // Gold & Copper Cubes
            if (abs(geom_N.y) > 0.5) {
                uv = (local_p.xz / b_half.xz) * 0.5 + 0.5;
                T = vec3<f32>(1.0, 0.0, 0.0);
                B = vec3<f32>(0.0, 0.0, 1.0) * sign(geom_N.y);
            } else if (abs(geom_N.x) > 0.5) {
                uv = vec2<f32>(local_p.z * sign(geom_N.x) / b_half.z, -local_p.y / b_half.y) * 0.5 + 0.5;
                T = vec3<f32>(0.0, 0.0, -1.0) * sign(geom_N.x);
                B = vec3<f32>(0.0, 1.0, 0.0);
            } else {
                uv = vec2<f32>(-local_p.x * sign(geom_N.z) / b_half.x, -local_p.y / b_half.y) * 0.5 + 0.5;
                T = vec3<f32>(1.0, 0.0, 0.0) * sign(geom_N.z);
                B = vec3<f32>(0.0, 1.0, 0.0);
            }
        }
        
        // --- 2. Trilinear Mipmapped Texture Sampling ---
        let tex_albedo = textureSample(t_albedo, s_sampler, uv, hit.mat_id).rgb;
        var tex_norm_raw = textureSample(t_normal, s_sampler, uv, hit.mat_id).rgb * 2.0 - 1.0;
        let tex_orm = textureSample(t_orm, s_sampler, uv, hit.mat_id);
        
        // Enhanced PBR Depth: Stronger normal depth on Tiles
        if (hit.mat_id == 0u) {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 2.6, tex_norm_raw.z);
        } else if (hit.mat_id == 1u) {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 0.6, tex_norm_raw.z);
        } else {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 0.8, tex_norm_raw.z);
        }

        let albedo = tex_albedo;
        // Deepened Crevice AO for Tiles
        let ao = select(tex_orm.r, pow(tex_orm.r, 2.0), hit.mat_id == 0u);
        let roughness = clamp(tex_orm.g, 0.04, 1.0);
        let metallic = tex_orm.b;
        
        let N = normalize(T * tex_norm_raw.x + B * tex_norm_raw.y + geom_N * tex_norm_raw.z);
        
        // --- 3. Microfacet Cook-Torrance GGX Lighting ---
        var F0 = vec3<f32>(0.04);
        F0 = mix(F0, albedo, metallic);
        
        let H = normalize(V + L);
        let NdotL = max(dot(N, L), 0.0);
        let NdotV = max(dot(N, V), 0.0001);
        
        let NDF = distribution_ggx(N, H, roughness);
        let G = geometry_smith(N, V, L, roughness);
        let F = fresnel_schlick(max(dot(H, V), 0.0), F0);
        let specular = (NDF * G * F) / (4.0 * NdotV * NdotL + 0.0001);
        
        let kS = F;
        var kD = vec3<f32>(1.0) - kS;
        kD = kD * (1.0 - metallic);
        
        // Raytraced Contact Soft Shadows
        var shadow = 1.0;
        if (light.light_dir.w > 0.5 && NdotL > 0.0) {
            let shadow_hit = map(hit_pos + geom_N * 0.01, L, 1000.0);
            if (shadow_hit.dist > 0.0) {
                shadow = 0.0;
            }
        }
        
        let direct = (kD * albedo / PI + specular) * radiance * NdotL * shadow;
        let ambient_sky = get_sky_color(N) * 0.22 * albedo * ao;
        
        final_color += throughput * (ambient_sky + direct);
        
        // Secondary Raytraced Specular Reflection
        if (metallic > 0.0 || roughness < 0.85) {
            rd = reflect(-V, N);
            ro = hit_pos + geom_N * 0.01;
            let F_env = fresnel_schlick_roughness(NdotV, F0, roughness);
            throughput *= F_env * (1.0 - roughness * 0.5);
        } else {
            break;
        }
    }
    return final_color;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let clip_to_world = camera.inv_view_proj;
    let ro = camera.camera_pos.xyz;
    
    // --- 4-Sample Rotated Grid Subpixel Anti-Aliasing (RGSS AA) ---
    let screen_dim = vec2<f32>(1920.0, 1080.0);
    let pixel_step = 2.0 / screen_dim;
    
    let subpixel_offsets = array<vec2<f32>, 4>(
        vec2<f32>(-0.375, -0.125),
        vec2<f32>( 0.125, -0.375),
        vec2<f32>( 0.375,  0.125),
        vec2<f32>(-0.125,  0.375)
    );
    
    var accumulated_hdr = vec3<f32>(0.0);
    
    for (var s = 0; s < 4; s++) {
        let jittered_ndc = in.ndc_pos + subpixel_offsets[s] * pixel_step;
        let ndc = vec4<f32>(jittered_ndc.x, jittered_ndc.y, 1.0, 1.0);
        var world_target = clip_to_world * ndc;
        world_target /= world_target.w;
        let rd = normalize(world_target.xyz - ro);
        
        accumulated_hdr += trace_ray(ro, rd);
    }
    
    let avg_hdr = accumulated_hdr * 0.25;
    
    // --- Post-Processing ---
    var hdr_color = avg_hdr * 1.15;
    var ldr_color = tonemap_aces(hdr_color);
    
    let uv = in.ndc_pos * 0.5;
    let vignette = 1.0 - dot(uv, uv) * 0.30;
    ldr_color *= clamp(vignette, 0.0, 1.0);
    
    let gamma = pow(ldr_color, vec3<f32>(1.0 / 2.2));
    let dither = (hash2(in.clip_position.xy) - 0.5) / 255.0;
    
    return vec4<f32>(gamma + dither, 1.0);
}
