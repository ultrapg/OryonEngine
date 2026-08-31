use cgmath::*;
use winit::event::*;
use winit::keyboard::{KeyCode, PhysicalKey};
use std::f32::consts::FRAC_PI_2;

const SAFE_FRAC_PI_2: f32 = FRAC_PI_2 - 0.0001;
const GRAVITY: f32 = -25.0;
const JUMP_SPEED: f32 = 10.0;
const PLAYER_HEIGHT: f32 = 2.0;

pub struct Aabb {
    pub min: Point3<f32>,
    pub max: Point3<f32>,
}

impl Aabb {
    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.x < other.max.x && self.max.x > other.min.x &&
        self.min.y < other.max.y && self.max.y > other.min.y &&
        self.min.z < other.max.z && self.max.z > other.min.z
    }
}

fn player_aabb(camera: &Camera) -> Aabb {
    Aabb {
        min: Point3::new(camera.position.x - 0.5, camera.position.y - PLAYER_HEIGHT, camera.position.z - 0.5),
        max: Point3::new(camera.position.x + 0.5, camera.position.y, camera.position.z + 0.5),
    }
}

pub struct Camera {
    pub position: Point3<f32>,
    pub yaw: Rad<f32>,
    pub pitch: Rad<f32>,
    pub velocity: Vector3<f32>,
    pub is_grounded: bool,
}

impl Camera {
    pub fn new<V: Into<Point3<f32>>, Y: Into<Rad<f32>>, P: Into<Rad<f32>>>(
        position: V,
        yaw: Y,
        pitch: P,
    ) -> Self {
        Self {
            position: position.into(),
            yaw: yaw.into(),
            pitch: pitch.into(),
            velocity: Vector3::new(0.0, 0.0, 0.0),
            is_grounded: false,
        }
    }

    pub fn calc_matrix(&self) -> Matrix4<f32> {
        let (sin_pitch, cos_pitch) = self.pitch.0.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.0.sin_cos();

        Matrix4::look_to_rh(
            self.position,
            Vector3::new(cos_pitch * cos_yaw, sin_pitch, cos_pitch * sin_yaw).normalize(),
            Vector3::unit_y(),
        )
    }

    pub fn forward(&self) -> Vector3<f32> {
        let (sin_pitch, cos_pitch) = self.pitch.0.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.0.sin_cos();
        Vector3::new(cos_pitch * cos_yaw, sin_pitch, cos_pitch * sin_yaw).normalize()
    }

    pub fn right(&self) -> Vector3<f32> {
        let (sin_yaw, cos_yaw) = self.yaw.0.sin_cos();
        Vector3::new(-sin_yaw, 0.0, cos_yaw).normalize()
    }
}

pub struct CameraController {
    amount_left: f32,
    amount_right: f32,
    amount_forward: f32,
    amount_backward: f32,
    is_jumping: bool,
    rotate_horizontal: f32,
    rotate_vertical: f32,
    speed: f32,
    sensitivity: f32,
}

impl CameraController {
    pub fn new(speed: f32, sensitivity: f32) -> Self {
        Self {
            amount_left: 0.0,
            amount_right: 0.0,
            amount_forward: 0.0,
            amount_backward: 0.0,
            is_jumping: false,
            rotate_horizontal: 0.0,
            rotate_vertical: 0.0,
            speed,
            sensitivity,
        }
    }

    pub fn process_keyboard(&mut self, key: PhysicalKey, state: ElementState) -> bool {
        let amount = if state == ElementState::Pressed { 1.0 } else { 0.0 };
        match key {
            PhysicalKey::Code(KeyCode::KeyW) | PhysicalKey::Code(KeyCode::ArrowUp) => {
                self.amount_forward = amount;
                true
            }
            PhysicalKey::Code(KeyCode::KeyS) | PhysicalKey::Code(KeyCode::ArrowDown) => {
                self.amount_backward = amount;
                true
            }
            PhysicalKey::Code(KeyCode::KeyA) | PhysicalKey::Code(KeyCode::ArrowLeft) => {
                self.amount_left = amount;
                true
            }
            PhysicalKey::Code(KeyCode::KeyD) | PhysicalKey::Code(KeyCode::ArrowRight) => {
                self.amount_right = amount;
                true
            }
            PhysicalKey::Code(KeyCode::Space) => {
                self.is_jumping = state == ElementState::Pressed;
                true
            }
            _ => false,
        }
    }

    pub fn process_mouse(&mut self, mouse_dx: f64, mouse_dy: f64) {
        self.rotate_horizontal = mouse_dx as f32;
        self.rotate_vertical = mouse_dy as f32;
    }

    pub fn update_camera(&mut self, camera: &mut Camera, dt: f32, colliders: &[Aabb]) {
        let (yaw_sin, yaw_cos) = camera.yaw.0.sin_cos();
        let forward = Vector3::new(yaw_cos, 0.0, yaw_sin).normalize();
        let right = Vector3::new(-yaw_sin, 0.0, yaw_cos).normalize();
        
        let mut move_dir = Vector3::new(0.0, 0.0, 0.0);
        move_dir += forward * (self.amount_forward - self.amount_backward);
        move_dir += right * (self.amount_right - self.amount_left);
        
        if move_dir.magnitude() > 0.0 {
            move_dir = move_dir.normalize();
        }

        let dx = move_dir.x * self.speed * dt;
        let dz = move_dir.z * self.speed * dt;

        camera.position.x += dx;
        for aabb in colliders {
            if player_aabb(camera).intersects(aabb) {
                if dx > 0.0 { camera.position.x = aabb.min.x - 0.501; }
                else if dx < 0.0 { camera.position.x = aabb.max.x + 0.501; }
            }
        }

        camera.position.z += dz;
        for aabb in colliders {
            if player_aabb(camera).intersects(aabb) {
                if dz > 0.0 { camera.position.z = aabb.min.z - 0.501; }
                else if dz < 0.0 { camera.position.z = aabb.max.z + 0.501; }
            }
        }

        if self.is_jumping && camera.is_grounded {
            camera.velocity.y = JUMP_SPEED;
            camera.is_grounded = false;
        }

        camera.velocity.y += GRAVITY * dt;
        let dy = camera.velocity.y * dt;
        camera.position.y += dy;

        camera.is_grounded = false;
        for aabb in colliders {
            if player_aabb(camera).intersects(aabb) {
                if dy < 0.0 {
                    camera.position.y = aabb.max.y + PLAYER_HEIGHT + 0.001;
                    camera.velocity.y = 0.0;
                    camera.is_grounded = true;
                } else if dy > 0.0 {
                    camera.position.y = aabb.min.y - 0.001;
                    camera.velocity.y = 0.0;
                }
            }
        }

        if camera.position.y < -50.0 {
            camera.position = Point3::new(0.0, 5.0, 10.0);
            camera.velocity.y = 0.0;
        }

        camera.yaw += Rad(self.rotate_horizontal) * self.sensitivity;
        camera.pitch += Rad(-self.rotate_vertical) * self.sensitivity;
        self.rotate_horizontal = 0.0;
        self.rotate_vertical = 0.0;

        if camera.pitch < -Rad(SAFE_FRAC_PI_2) {
            camera.pitch = -Rad(SAFE_FRAC_PI_2);
        } else if camera.pitch > Rad(SAFE_FRAC_PI_2) {
            camera.pitch = Rad(SAFE_FRAC_PI_2);
        }
    }
}
