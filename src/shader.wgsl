struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: CameraUniform;

struct LightUniform {
    light_dir: vec4<f32>,       // xyz: dir, w: shadows_enabled (1.0 or 0.0)
    light_color: vec4<f32>,     // xyz: color, w: ambient_intensity
    engine_config: vec4<f32>,   // x: aa_samples (1, 2, 4), y: pom_mode (0=off, 1=med, 2=high, 3=ultra), z: reflections_bounces (0, 1, 3), w: lod_bias (0.0 to 3.0)
    screen_size: vec4<f32>,     // x: width, y: height, z: time, w: unused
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
    let inv_d = 1.0 / ray_dir;
    let t0 = (box_min - ray_origin) * inv_d;
    let t1 = (box_max - ray_origin) * inv_d;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let t_enter = max(max(tmin.x, tmin.y), tmin.z);
    let t_exit = min(min(tmax.x, tmax.y), tmax.z);

    if (t_enter > t_exit || t_exit < 0.0) { return hit; }
    hit.dist = select(t_enter, t_exit, t_enter < 0.0);
    if (hit.dist < 0.0) { return hit; }

    let p = ray_origin + ray_dir * hit.dist;
    let eps = 0.0008;
    if (abs(p.x - box_min.x) < eps) { hit.normal = vec3<f32>(-1.0, 0.0, 0.0); }
    else if (abs(p.x - box_max.x) < eps) { hit.normal = vec3<f32>(1.0, 0.0, 0.0); }
    else if (abs(p.y - box_min.y) < eps) { hit.normal = vec3<f32>(0.0, -1.0, 0.0); }
    else if (abs(p.y - box_max.y) < eps) { hit.normal = vec3<f32>(0.0, 1.0, 0.0); }
    else if (abs(p.z - box_min.z) < eps) { hit.normal = vec3<f32>(0.0, 0.0, -1.0); }
    else { hit.normal = vec3<f32>(0.0, 0.0, 1.0); }
    return hit;
}

fn map(ray_origin: vec3<f32>, ray_dir: vec3<f32>, max_dist: f32) -> HitRecord {
    var closest: HitRecord; closest.dist = max_dist;
    let count = arrayLength(&boxes);
    for (var i = 0u; i < count; i++) {
        let b = boxes[i];
        let hit = intersect_aabb(ray_origin, ray_dir, b.min.xyz, b.max.xyz);
        if (hit.dist > 0.0 && hit.dist < closest.dist) {
            closest = hit;
            closest.color = b.color.rgb;
            closest.mat_id = u32(b.material.w);
            closest.box_min = b.min.xyz;
            closest.box_max = b.max.xyz;
        }
    }
    if (closest.dist >= max_dist) { closest.dist = -1.0; }
    return closest;
}

const PI: f32 = 3.14159265359;

fn distribution_ggx(N: vec3<f32>, H: vec3<f32>, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let NdotH = max(dot(N, H), 0.0);
    let NdotH2 = NdotH * NdotH;
    let denom = (NdotH2 * (a2 - 1.0) + 1.0);
    return a2 / (PI * denom * denom + 0.0000001);
}

fn geometry_schlick_ggx(NdotV: f32, roughness: f32) -> f32 {
    let r = (roughness + 1.0);
    let k = (r * r) / 8.0;
    return NdotV / (NdotV * (1.0 - k) + k);
}

fn geometry_smith(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, roughness: f32) -> f32 {
    let NdotV = max(dot(N, V), 0.0);
    let NdotL = max(dot(N, L), 0.0);
    return geometry_schlick_ggx(NdotV, roughness) * geometry_schlick_ggx(NdotL, roughness);
}

fn fresnel_schlick(cos_theta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn fresnel_schlick_roughness(cos_theta: f32, F0: vec3<f32>, roughness: f32) -> vec3<f32> {
    return F0 + (max(vec3<f32>(1.0 - roughness), F0) - F0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn get_sky_color(ray_dir: vec3<f32>) -> vec3<f32> {
    let sun_dir = normalize(-light.light_dir.xyz);
    let sun_cos = max(dot(ray_dir, sun_dir), 0.0);
    let sun_disk = pow(sun_cos, 1200.0) * 8.0 + pow(sun_cos, 64.0) * 0.8;
    
    let horizon_blend = clamp(ray_dir.y * 2.5, 0.0, 1.0);
    let zenith_color = vec3<f32>(0.08, 0.28, 0.65);
    let horizon_color = vec3<f32>(0.65, 0.78, 0.92);
    let ground_color = vec3<f32>(0.12, 0.14, 0.18);
    
    var sky = mix(horizon_color, zenith_color, horizon_blend);
    if (ray_dir.y < 0.0) {
        sky = mix(horizon_color, ground_color, clamp(-ray_dir.y * 4.0, 0.0, 1.0));
    }
    return sky + vec3<f32>(1.0, 0.92, 0.82) * sun_disk;
}

/// Real-time Raytraced Parallax Occlusion Mapping (POM)
fn parallax_occlusion_mapping(tex_coords: vec2<f32>, view_dir_tangent: vec3<f32>, height_scale: f32, layer_idx: u32, pom_mode: f32) -> vec2<f32> {
    if (pom_mode < 0.5) {
        return tex_coords;
    }

    let min_layers = select(4.0, select(8.0, 12.0, pom_mode > 2.5), pom_mode > 1.5);
    let max_layers = select(8.0, select(16.0, 28.0, pom_mode > 2.5), pom_mode > 1.5);
    
    let num_layers = mix(max_layers, min_layers, max(abs(view_dir_tangent.z), 0.0));
    let layer_depth = 1.0 / num_layers;
    var current_layer_depth = 0.0;
    
    let p = view_dir_tangent.xy / max(abs(view_dir_tangent.z), 0.001) * height_scale;
    let delta_tex_coords = p / num_layers;
    
    var current_tex_coords = tex_coords;
    var current_depth_map_val = 1.0 - textureSampleBias(t_orm, s_sampler, current_tex_coords, layer_idx, light.engine_config.w).a;
    
    var i = 0.0;
    while (current_layer_depth < current_depth_map_val && i < num_layers) {
        current_tex_coords -= delta_tex_coords;
        current_depth_map_val = 1.0 - textureSampleBias(t_orm, s_sampler, current_tex_coords, layer_idx, light.engine_config.w).a;
        current_layer_depth += layer_depth;
        i += 1.0;
    }
    
    // Sub-layer Interpolation for smooth surface continuity
    let prev_tex_coords = current_tex_coords + delta_tex_coords;
    let after_depth = current_depth_map_val - current_layer_depth;
    let prev_orm_depth = 1.0 - textureSampleBias(t_orm, s_sampler, prev_tex_coords, layer_idx, light.engine_config.w).a;
    let before_depth = prev_orm_depth - current_layer_depth + layer_depth;
    
    let weight = after_depth / (after_depth - before_depth + 0.00001);
    return prev_tex_coords * weight + current_tex_coords * (1.0 - weight);
}

fn trace_ray(ray_origin: vec3<f32>, ray_dir: vec3<f32>) -> vec3<f32> {
    var ro = ray_origin;
    var rd = ray_dir;
    var throughput = vec3<f32>(1.0);
    var final_color = vec3<f32>(0.0);
    
    let L = normalize(-light.light_dir.xyz);
    let radiance = light.light_color.rgb * 4.2;
    let max_bounces = u32(light.engine_config.z);
    let pom_mode = light.engine_config.y;
    let lod_bias = light.engine_config.w;
    
    for (var bounce = 0u; bounce <= max_bounces; bounce++) {
        let hit = map(ro, rd, 120.0);
        if (hit.dist < 0.0) {
            final_color += throughput * get_sky_color(rd);
            break;
        }
        
        let hit_pos = ro + rd * hit.dist;
        var geom_N = hit.normal;
        let V = -rd;
        
        // --- 1. Compute Tangent Basis & UVs ---
        var uv = vec2<f32>(0.0);
        var T = vec3<f32>(1.0, 0.0, 0.0);
        var B = vec3<f32>(0.0, 0.0, 1.0);
        
        let b_center = (hit.box_min + hit.box_max) * 0.5;
        let b_half = (hit.box_max - hit.box_min) * 0.5;
        let local_p = hit_pos - b_center;
        
        if (hit.mat_id == 0u) {
            // Ground Platform Tiles
            uv = hit_pos.xz * 0.25;
            T = vec3<f32>(1.0, 0.0, 0.0);
            B = vec3<f32>(0.0, 0.0, 1.0);
            
            let v_tangent = vec3<f32>(dot(V, T), dot(V, B), dot(V, geom_N));
            uv = parallax_occlusion_mapping(uv, normalize(v_tangent), 0.045, 0u, pom_mode);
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
        
        // --- 2. Texture Sampling with dynamic LOD bias ---
        let tex_albedo = textureSampleBias(t_albedo, s_sampler, uv, hit.mat_id, lod_bias).rgb;
        var tex_norm_raw = textureSampleBias(t_normal, s_sampler, uv, hit.mat_id, lod_bias).rgb * 2.0 - 1.0;
        let tex_orm = textureSampleBias(t_orm, s_sampler, uv, hit.mat_id, lod_bias);
        
        if (hit.mat_id == 0u) {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 2.6, tex_norm_raw.z);
        } else if (hit.mat_id == 1u) {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 0.6, tex_norm_raw.z);
        } else {
            tex_norm_raw = vec3<f32>(tex_norm_raw.xy * 0.8, tex_norm_raw.z);
        }

        let albedo = tex_albedo;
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
        
        // Raytraced Soft Shadows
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
        if (bounce < max_bounces && (metallic > 0.0 || roughness < 0.85)) {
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
    
    let screen_dim = max(light.screen_size.xy, vec2<f32>(800.0, 600.0));
    let pixel_step = 2.0 / screen_dim;
    
    let subpixel_offsets = array<vec2<f32>, 4>(
        vec2<f32>(-0.375, -0.125),
        vec2<f32>( 0.125, -0.375),
        vec2<f32>( 0.375,  0.125),
        vec2<f32>(-0.125,  0.375)
    );
    
    var accumulated_hdr = vec3<f32>(0.0);
    let sample_count = u32(light.engine_config.x);
    
    if (sample_count <= 1u) {
        let ndc = vec4<f32>(in.ndc_pos.x, in.ndc_pos.y, 1.0, 1.0);
        var world_target = clip_to_world * ndc;
        world_target /= world_target.w;
        let rd = normalize(world_target.xyz - ro);
        accumulated_hdr = trace_ray(ro, rd);
    } else if (sample_count == 2u) {
        for (var s = 0; s < 2; s++) {
            let jittered_ndc = in.ndc_pos + subpixel_offsets[s * 2] * pixel_step;
            let ndc = vec4<f32>(jittered_ndc.x, jittered_ndc.y, 1.0, 1.0);
            var world_target = clip_to_world * ndc;
            world_target /= world_target.w;
            let rd = normalize(world_target.xyz - ro);
            accumulated_hdr += trace_ray(ro, rd);
        }
        accumulated_hdr *= 0.5;
    } else {
        for (var s = 0; s < 4; s++) {
            let jittered_ndc = in.ndc_pos + subpixel_offsets[s] * pixel_step;
            let ndc = vec4<f32>(jittered_ndc.x, jittered_ndc.y, 1.0, 1.0);
            var world_target = clip_to_world * ndc;
            world_target /= world_target.w;
            let rd = normalize(world_target.xyz - ro);
            accumulated_hdr += trace_ray(ro, rd);
        }
        accumulated_hdr *= 0.25;
    }
    
    // --- Post-Processing ---
    var hdr_color = accumulated_hdr * 1.15;
    var ldr_color = tonemap_aces(hdr_color);
    
    let uv = in.ndc_pos * 0.5;
    let vignette = 1.0 - dot(uv, uv) * 0.30;
    ldr_color *= clamp(vignette, 0.0, 1.0);
    
    // The surface format is sRGB, so we should NOT manually gamma correct here.
    // Doing so results in double-gamma (washed out colors).
    let final_color = ldr_color;
    let dither = (hash2(in.clip_position.xy) - 0.5) / 255.0;
    
    return vec4<f32>(final_color + dither, 1.0);
}
