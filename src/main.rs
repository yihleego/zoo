use avian3d::prelude::*;
use bevy::color::palettes::css;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::scene::SceneInstanceReady;
use bevy_tnua::builtins::*;
use bevy_tnua::{
    TnuaAnimatingState, TnuaAnimatingStateDirective, builtins::TnuaBuiltinJumpMemory, prelude::*,
};
use bevy_tnua_avian3d::prelude::*;
use std::f32::consts::PI;

const GLTF_PATH: &str = "models/animal-cat.glb";
const ANIM_PATH: &str = "models/animal-bunny.glb";
const ANIMATIONS: [&str; 3] = ["static", "walk", "run"];

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            PhysicsPlugins::default(),
            TnuaControllerPlugin::<ControlScheme>::new(FixedUpdate),
            TnuaAvian3dPlugin::new(FixedUpdate),
        ))
        .add_systems(Startup, (setup_level, setup_player))
        .add_systems(
            FixedUpdate,
            (apply_controls).in_set(TnuaUserControlsSystems),
        )
        .add_systems(FixedUpdate, (follow_player_camera, handle_animating))
        .run();
}

#[derive(Component)]
struct Player;

#[derive(Component)]
struct FollowCamera {
    offset: Vec3,
    smoothing: f32,
}

#[derive(Component)]
struct CarControllerState {
    speed: f32,
}

const MAX_FORWARD_SPEED: f32 = 12.0;
const MAX_REVERSE_SPEED: f32 = 5.0;
const FORWARD_ACCELERATION: f32 = 24.0;
const REVERSE_ACCELERATION: f32 = 18.0;
const COAST_DECELERATION: f32 = 12.0;
const TURN_SPEED: f32 = 2.6;

#[derive(TnuaScheme)]
#[scheme(basis = TnuaBuiltinWalk)]
enum ControlScheme {
    Jump(TnuaBuiltinJump),
}

impl Default for ControlSchemeConfig {
    fn default() -> Self {
        ControlSchemeConfig {
            basis: TnuaBuiltinWalkConfig {
                speed: 1.0,
                turning_angvel: 15.0,
                // The `float_height` must be greater (even if by little) from the distance between
                // the character's center and the lowest point of its collider.
                float_height: 0.05,
                // `TnuaBuiltinWalkConfig` has many other fields for customizing the movement - but
                // they have sensible defaults. Refer to the `TnuaBuiltinWalkConfig`'s
                // documentation to learn what they do.
                ..default()
            },
            jump: TnuaBuiltinJumpConfig {
                // The height is the only mandatory field of the jump action.
                height: 5.0,
                // `TnuaBuiltinJump` also has customization fields with sensible defaults.
                ..default()
            },
        }
    }
}

// This enum projects the player's state into something we can use to decide which animation to
// play. Each variant of this enum corresponds to an animation, and the variant data can affect the
// animation's parameters.
//
// By itself this does not do much, but we can attach a `TnuaAnimatingState<AnimationState>`
// component to the player entity and use it to track the animating state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimationState {
    Standing,
    Running(f32),
    Jumping,
    Falling,
}

#[derive(Resource)]
struct Animations {
    animations: HashMap<String, AnimationNodeIndex>,
    graph_handle: Handle<AnimationGraph>,
}

// No Tnua-related setup here - this is just normal Bevy (and Avian) stuff.
fn setup_level(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 6.0, -10.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        FollowCamera {
            offset: Vec3::new(0.0, 5.0, 9.0),
            smoothing: 8.0,
        },
    ));

    commands.spawn((PointLight::default(), Transform::from_xyz(5.0, 5.0, 5.0)));

    // A directly-down light to tell where the player is going to land.
    commands.spawn((
        DirectionalLight {
            illuminance: 4000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::default().looking_at(-Vec3::Y, Vec3::Z),
    ));

    // Spawn the ground.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(128.0, 128.0))),
        MeshMaterial3d(materials.add(Color::WHITE)),
        RigidBody::Static,
        Collider::half_space(Vec3::Y),
    ));

    // Spawn a little platform for the player to jump on.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(4.0, 1.0, 4.0))),
        MeshMaterial3d(materials.add(Color::from(css::GRAY))),
        Transform::from_xyz(-6.0, 2.0, 0.0),
        RigidBody::Static,
        Collider::cuboid(4.0, 1.0, 4.0),
    ));
}

fn setup_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut control_scheme_configs: ResMut<Assets<ControlSchemeConfig>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let clips = (0..ANIMATIONS.len())
        .into_iter()
        .map(|i| asset_server.load(GltfAssetLabel::Animation(i).from_asset(ANIM_PATH)))
        .collect::<Vec<_>>();

    // Build the animation graph
    let (graph, node_indices) = AnimationGraph::from_clips(clips);

    //print!("len {}, {}", ANIMATIONS.len(), node_indices.len());
    let mut animations = HashMap::<String, AnimationNodeIndex>::new();
    for i in 0..ANIMATIONS.len() {
        let node_index = node_indices[i];
        let name = ANIMATIONS[i].to_string();
        animations.insert(name, node_index);
    }

    // Keep our animation graph in a Resource so that it can be inserted onto
    // the correct entity once the scene actually loads.
    let graph_handle = graphs.add(graph);
    commands.insert_resource(Animations {
        animations,
        graph_handle,
    });

    commands
        .spawn((
            //SceneRoot(asset_server.load("KayKit_Adventurers_1.0_FREE/Characters/gltf/Knight.glb#Scene0")),
            Player,
            Transform::from_xyz(0.0, 2.0, 0.0),
            CarControllerState { speed: 0.0 },
            // We'll need this in the `handle_animating` system to keep track of the players animating
            // state.
            TnuaAnimatingState::<AnimationState>::default(),
            // The player character needs to be configured as a dynamic rigid body of the physics
            // engine.
            RigidBody::Dynamic,
            Collider::capsule_endpoints(0.5, Vec3::Y * (1.0 + 0.5), Vec3::Y * 0.5),
            // This is Tnua's interface component.
            TnuaController::<ControlScheme>::default(),
            // The configuration asset can be loaded from a file, but here we are creating it by code
            // and injecting it to the assets resource.
            TnuaConfig::<ControlScheme>(control_scheme_configs.add(ControlSchemeConfig::default())),
            // A sensor shape is not strictly necessary, but without it we'll get weird results.
            TnuaAvian3dSensorShape(Collider::cylinder(0.49, 0.0)),
            // Tnua can fix the rotation, but the character will still get rotated before it can do so.
            // By locking the rotation we can prevent this.
            LockedAxes::ROTATION_LOCKED.unlock_rotation_y(),
        ))
        .with_children(|parent| {
            // Model with rotation
            parent
                .spawn((
                    SceneRoot(asset_server.load(GltfAssetLabel::Scene(0).from_asset(GLTF_PATH))),
                    Transform::from_rotation(Quat::from_rotation_y(PI)),
                ))
                .observe(play_animation_when_ready);
            // Shadow
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(2., 0.02))),
                MeshMaterial3d(materials.add(Color::srgba(0.1, 0.1, 0.9, 0.5))),
            ));
        });
}

fn play_animation_when_ready(
    scene_ready: On<SceneInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    mut players: Query<(Entity, &mut AnimationPlayer)>,
    animations: Res<Animations>,
) {
    for child in children.iter_descendants(scene_ready.entity) {
        if let Ok(_) = players.get_mut(child) {
            // Add the animation graph. This only needs to be done once to
            // connect the animation player to the mesh.
            commands
                .entity(child)
                .insert(AnimationGraphHandle(animations.graph_handle.clone()));
        }
    }
}

fn apply_controls(
    time: Res<Time<Fixed>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut query: Query<(
        &mut TnuaController<ControlScheme>,
        &mut Transform,
        &mut CarControllerState,
    )>,
) {
    let Ok((mut controller, mut transform, mut car_state)) = query.single_mut() else {
        return;
    };
    controller.initiate_action_feeding();

    let delta_secs = time.delta_secs();
    let throttle = keyboard.pressed(KeyCode::KeyW);
    let reverse = keyboard.pressed(KeyCode::KeyS);
    let turn_input = if keyboard.pressed(KeyCode::KeyA) {
        1.0
    } else if keyboard.pressed(KeyCode::KeyD) {
        -1.0
    } else {
        0.0
    };

    if throttle {
        car_state.speed =
            (car_state.speed + FORWARD_ACCELERATION * delta_secs).min(MAX_FORWARD_SPEED);
    } else if reverse {
        car_state.speed =
            (car_state.speed - REVERSE_ACCELERATION * delta_secs).max(-MAX_REVERSE_SPEED);
    } else {
        let coast_step = COAST_DECELERATION * delta_secs;
        if car_state.speed > 0.0 {
            car_state.speed = (car_state.speed - coast_step).max(0.0);
        } else if car_state.speed < 0.0 {
            car_state.speed = (car_state.speed + coast_step).min(0.0);
        }
    }

    let turn_scale = if car_state.speed.abs() > 0.1 {
        (car_state.speed.abs() / MAX_FORWARD_SPEED).clamp(0.35, 1.0)
    } else {
        0.35
    };
    let turn_direction = if car_state.speed >= 0.0 { 1.0 } else { -1.0 };
    transform.rotate_y(turn_input * turn_direction * TURN_SPEED * turn_scale * delta_secs);

    let forward = transform.forward().as_vec3();
    let desired_motion = forward * car_state.speed;

    // Feed the jump action every frame as long as the player holds the jump button. If the player
    // stops holding the jump button, simply stop feeding the action.
    let jump = keyboard.pressed(KeyCode::Space);
    if jump {
        controller.action(ControlScheme::Jump(TnuaBuiltinJump {
            allow_in_air: false,
            // We also want to be able to jump from a climb.
            //|| current_action_discriminant == Some(ControlSchemeActionDiscriminant::Climb),
            ..default()
        }));
    }

    // Set the basis every frame. Even if the player doesn't move - just use `desired_velocity:
    // Vec3::ZERO` to reset the previous frame's input.
    controller.basis = TnuaBuiltinWalk {
        // The `desired_motion` determines how the character will move.
        desired_motion,
        desired_forward: Dir3::new(forward).ok(),
    };
}

fn follow_player_camera(
    time: Res<Time>,
    player: Single<&Transform, (With<Player>, Without<Camera3d>)>,
    camera: Single<(&mut Transform, &FollowCamera), (With<Camera3d>, Without<Player>)>,
) {
    let player_transform = *player;
    let (mut camera_transform, follow_camera) = camera.into_inner();

    let backward = -player_transform.forward().as_vec3();
    let target_translation = player_transform.translation
        + Vec3::Y * follow_camera.offset.y
        + backward * follow_camera.offset.z;
    let lerp_factor = 1.0 - (-follow_camera.smoothing * time.delta_secs()).exp();

    camera_transform.translation = camera_transform
        .translation
        .lerp(target_translation, lerp_factor);
    camera_transform.look_at(player_transform.translation + Vec3::Y * 1.5, Vec3::Y);
}

// This is the important system for this example
fn handle_animating(
    mut player_query: Query<(
        &TnuaController<ControlScheme>,
        &mut TnuaAnimatingState<AnimationState>,
    )>,
    mut animation_player_query: Query<&mut AnimationPlayer>,
    animation_nodes: Option<Res<Animations>>,
) {
    // An actual game should match the animation player and the controller. Here we cheat for
    // simplicity and use the only controller and only player.
    let Ok((controller, mut animating_state)) = player_query.single_mut() else {
        return;
    };
    let Ok(mut animation_player) = animation_player_query.single_mut() else {
        return;
    };
    let Some(animation_nodes) = animation_nodes else {
        return;
    };

    // Here we use the data from TnuaController to determine what the character is currently doing,
    // so that we can later use that information to decide which animation to play.

    // First we look at the `action_name` to determine which action (if at all) the character is
    // currently performing:
    let current_status_for_animating = match controller.current_action.as_ref() {
        Some(ControlSchemeActionState::Jump(state)) => {
            // Depending on the state of the jump, we need to decide if we want to play the jump
            // animation or the fall animation.
            match state.memory {
                TnuaBuiltinJumpMemory::NoJump => return,
                TnuaBuiltinJumpMemory::StartingJump { .. } => AnimationState::Jumping,
                TnuaBuiltinJumpMemory::SlowDownTooFastSlopeJump { .. } => AnimationState::Jumping,
                TnuaBuiltinJumpMemory::MaintainingJump { .. } => AnimationState::Jumping,
                TnuaBuiltinJumpMemory::StoppedMaintainingJump => AnimationState::Jumping,
                TnuaBuiltinJumpMemory::FallSection => AnimationState::Falling,
            }
        }
        // None means that no action is currently being performed - which means the animation
        // should be decided by the basis.
        None => {
            // If there is no action going on, we'll base the animation on the state of the
            // basis.
            if controller.basis_memory.standing_on_entity().is_none() {
                // The walk basis keeps track of what the character is standing on. If it doesn't
                // stand on anything, `standing_on_entity` will be empty - which means the
                // character has walked off a cliff and needs to fall.
                AnimationState::Falling
            } else {
                let speed = controller.basis_memory.running_velocity.length();
                if 0.01 < speed {
                    AnimationState::Running(0.1 * speed)
                } else {
                    AnimationState::Standing
                }
            }
        }
    };

    let animating_directive = animating_state.update_by_discriminant(current_status_for_animating);

    match animating_directive {
        TnuaAnimatingStateDirective::Maintain { state } => {
            // `Maintain` means that we did not switch to a different variant, so there is no need
            // to change animations.

            // Specifically for the running animation, even when the state remains the speed can
            // still change. When it does, we simply need to update the speed in the animation
            // player.
            if let AnimationState::Running(speed) = state
                && let Some(animation) =
                    animation_player.animation_mut(animation_nodes.animations["walk"])
            {
                animation.set_speed(*speed);
            }
        }
        TnuaAnimatingStateDirective::Alter {
            old_state: _,
            state,
        } => {
            // `Alter` means that we have switched to a different variant and need to play a
            // different animation.

            // First - stop the currently running animation. We don't check which one is running
            // here because we just assume it belongs to the old state, but more sophisticated code
            // can try to phase from the old animation to the new one.
            animation_player.stop_all();

            // Depending on the new state, we choose the animation to run and its parameters (here
            // they are the speed and whether or not to repeat)
            match state {
                AnimationState::Standing => {
                    animation_player
                        .start(animation_nodes.animations["static"])
                        .set_speed(1.0)
                        .repeat();
                }
                AnimationState::Running(speed) => {
                    animation_player
                        .start(animation_nodes.animations["walk"])
                        // The running animation, in particular, has a speed that depends on how
                        // fast the character is running. Note that if the speed changes while the
                        // character is still running we won't get `Alter` again - so it's
                        // important to also update the speed in `Maintain { State: Running }`.
                        .set_speed(*speed)
                        .repeat();
                }
                AnimationState::Jumping => {
                    animation_player
                        .start(animation_nodes.animations["run"])
                        .set_speed(2.0);
                }
                AnimationState::Falling => {
                    animation_player
                        .start(animation_nodes.animations["static"])
                        .set_speed(1.0);
                }
            }
        }
    }
}
