use bevy::app::{App, Plugin, Update};
use bevy::input::ButtonInput;
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::math::{EulerRot, Quat, Vec2, Vec3};
use bevy::prelude::{Component, MessageReader, MouseButton, Query, Res, Transform};
use std::f32::consts::FRAC_PI_2;

#[derive(Default)]
pub struct CameraControllerPlugin;

impl Plugin for CameraControllerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_camera);
    }
}

#[derive(Component, Debug)]
pub struct CameraController {
    pub distance: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub focus: Vec3,
}

impl Default for CameraController {
    fn default() -> Self {
        Self {
            distance: 25.0,
            pitch: 0.0,
            yaw: 0.0,
            focus: Vec3::new(0.0, 10.0, 8.0),
        }
    }
}

fn update_camera(
    mut query: Query<(&mut CameraController, &mut Transform)>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut mouse_wheel: MessageReader<MouseWheel>,
    mouse_button: Res<ButtonInput<MouseButton>>,
) {
    let Ok((mut controller, mut transform)) = query.single_mut() else {
        return;
    };

    // Zoom
    for event in mouse_wheel.read() {
        controller.distance -= event.y;
        controller.distance = controller.distance.max(1.0);
    }

    let mut delta = Vec2::ZERO;
    for event in mouse_motion.read() {
        delta += event.delta;
    }

    // Rotate
    if mouse_button.pressed(MouseButton::Right) {
        controller.yaw -= delta.x * 0.005;
        controller.pitch -= delta.y * 0.005;
        controller.pitch = controller.pitch.clamp(0.01 - FRAC_PI_2, 0.0);
    }

    // Move
    if mouse_button.pressed(MouseButton::Middle) {
        let fwd = *transform.forward();
        let right_vec = *transform.right();
        let forward = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let right = Vec3::new(right_vec.x, 0.0, right_vec.z).normalize_or_zero();
        let pan_speed = controller.distance * 0.002;
        controller.focus -= right * delta.x * pan_speed;
        controller.focus += forward * delta.y * pan_speed;
    }

    // Apply
    let rot = Quat::from_euler(EulerRot::YXZ, controller.yaw, controller.pitch, 0.0);
    transform.translation = controller.focus + rot * Vec3::Z * controller.distance;
    transform.look_at(controller.focus, Vec3::Y);
}
