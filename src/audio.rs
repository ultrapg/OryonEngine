use cgmath::{InnerSpace, Vector3};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioVolume {
    Muted,
    Vol25,
    Vol50,
    Vol75,
    Vol100,
}

impl AudioVolume {
    pub fn as_f32(&self) -> f32 {
        match self {
            AudioVolume::Muted => 0.0,
            AudioVolume::Vol25 => 0.25,
            AudioVolume::Vol50 => 0.50,
            AudioVolume::Vol75 => 0.75,
            AudioVolume::Vol100 => 1.00,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            AudioVolume::Muted => "MUTED",
            AudioVolume::Vol25 => "25%",
            AudioVolume::Vol50 => "50%",
            AudioVolume::Vol75 => "75%",
            AudioVolume::Vol100 => "100%",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            AudioVolume::Vol100 => AudioVolume::Vol75,
            AudioVolume::Vol75 => AudioVolume::Vol50,
            AudioVolume::Vol50 => AudioVolume::Vol25,
            AudioVolume::Vol25 => AudioVolume::Muted,
            AudioVolume::Muted => AudioVolume::Vol100,
        }
    }
}

pub struct AudioEngine {
    _stream: Option<OutputStream>,
    _stream_handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    pub emitter_pos: Vector3<f32>,
    pub base_gain: f32,
}

fn intersect_ray_aabb(ro: Vector3<f32>, rd: Vector3<f32>, min: Vector3<f32>, max: Vector3<f32>) -> Option<f32> {
    let inv_d = Vector3::new(1.0 / rd.x, 1.0 / rd.y, 1.0 / rd.z);
    let t0_vec = min - ro;
    let t0 = Vector3::new(t0_vec.x * inv_d.x, t0_vec.y * inv_d.y, t0_vec.z * inv_d.z);
    let t1_vec = max - ro;
    let t1 = Vector3::new(t1_vec.x * inv_d.x, t1_vec.y * inv_d.y, t1_vec.z * inv_d.z);

    let tmin = Vector3::new(t0.x.min(t1.x), t0.y.min(t1.y), t0.z.min(t1.z));
    let tmax = Vector3::new(t0.x.max(t1.x), t0.y.max(t1.y), t0.z.max(t1.z));

    let tnear = tmin.x.max(tmin.y).max(tmin.z);
    let tfar = tmax.x.min(tmax.y).min(tmax.z);

    if tnear > tfar || tfar < 0.0 {
        None
    } else {
        Some(if tnear > 0.0 { tnear } else { tfar })
    }
}

impl AudioEngine {
    pub fn new(music_path: &str) -> Result<Self, String> {
        let emitter_pos = Vector3::new(0.0, 2.5, 0.0);
        let base_gain = 0.85;

        let (stream, stream_handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(e) => {
                log::warn!("Audio device initialization failed: {}. Running in silent mode.", e);
                (None, None)
            }
        };

        let mut sink = None;

        if let Some(ref handle) = stream_handle {
            if !Path::new(music_path).exists() {
                return Err(format!("Audio file not found at path: '{}'", music_path));
            }

            let file = File::open(music_path)
                .map_err(|e| format!("Failed to open audio file '{}': {}", music_path, e))?;
            let reader = BufReader::new(file);
            let decoder = Decoder::new(reader)
                .map_err(|e| format!("Failed to decode audio file '{}': {}", music_path, e))?;
            let looped = decoder.repeat_infinite();

            if let Ok(s) = Sink::try_new(handle) {
                s.append(looped);
                s.set_volume(0.65);
                sink = Some(s);
            }
        }

        Ok(Self {
            _stream: stream,
            _stream_handle: stream_handle,
            sink,
            emitter_pos,
            base_gain,
        })
    }

    /// Updates 3D spatial attenuation and acoustic raytracing against scene obstacles
    pub fn update(
        &mut self,
        camera_pos: Vector3<f32>,
        _camera_forward: Vector3<f32>,
        _camera_right: Vector3<f32>,
        scene_boxes: &[(Vector3<f32>, Vector3<f32>)], // (min, max) AABBs
        volume_setting: AudioVolume,
    ) {
        let master_vol = volume_setting.as_f32();
        if master_vol <= 0.0 {
            if let Some(ref s) = self.sink {
                s.set_volume(0.0);
            }
            return;
        }

        let to_listener = camera_pos - self.emitter_pos;
        let dist = to_listener.magnitude().max(0.1);
        let dir_to_listener = to_listener / dist;

        // --- 1. Acoustic Distance Attenuation ---
        let ref_dist = 6.0f32;
        let dist_factor = if dist <= ref_dist {
            1.0
        } else {
            (ref_dist / dist).powf(0.70).max(0.15)
        };

        // --- 2. Raytraced Line-of-Sight Occlusion ---
        let mut occlusion = 0.0f32;
        for (b_min, b_max) in scene_boxes {
            // Ignore ground platform for obstruction calculation
            if (b_max.y - b_min.y) < 1.5 && (b_max.x - b_min.x) > 20.0 {
                continue;
            }
            if let Some(hit_t) = intersect_ray_aabb(self.emitter_pos, dir_to_listener, *b_min, *b_max) {
                if hit_t > 0.2 && hit_t < dist - 0.2 {
                    // Solid obstacle blocks direct line-of-sight
                    occlusion = (occlusion + 0.40).min(0.55);
                }
            }
        }

        let total_vol = (self.base_gain * master_vol * dist_factor * (1.0 - occlusion)).clamp(0.0, 1.0);

        if let Some(ref s) = self.sink {
            s.set_volume(total_vol);
        }
    }
}
