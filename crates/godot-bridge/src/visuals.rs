use std::fmt::Write as _;

use combat_core::{
    ActionState, ArenaSimulation, FighterArchetype, FighterState, FrameStateKind, LocomotionState,
    MAX_ACTIVE_PROJECTILES, MatchSimulation, Projectile, ProjectileKind, SIMULATION_HZ, SimConfig,
    StepDirection, effect_spec, move_spec,
};
use godot::classes::base_material_3d::Transparency;
use godot::classes::environment::BgMode;
use godot::classes::text_server::AutowrapMode;
use godot::classes::{
    BoxMesh, Camera3D, CanvasLayer, CapsuleMesh, CylinderMesh, DirectionalLight3D, Environment,
    Material, Mesh, MeshInstance3D, Node, Node3D, ProceduralSkyMaterial, RichTextLabel, Sky,
    SphereMesh, StandardMaterial3D, TorusMesh, WorldEnvironment,
};
use godot::prelude::*;

use crate::hud_bars::{HUD_BARS_BOTTOM, HudBars};
use crate::input_poller::{MatchupPreset, P2ControlMode, boost_key_label};

/// Longest step a node can take in one tick and still be interpolated. The fastest thing in the
/// arena covers 0.42 m per tick.
const MAX_INTERPOLATED_STEP: f32 = 1.0;

/// Moves a node once per tick. Godot interpolates between ticks, except across jumps.
struct Mover {
    node: Gd<Node3D>,
    shown_at: Option<Vector3>,
}

impl Mover {
    const fn new(node: Gd<Node3D>) -> Self {
        Self {
            node,
            shown_at: None,
        }
    }

    fn move_to(&mut self, position: Vector3) {
        if self.shown_at == Some(position) {
            return;
        }
        self.node.set_position(position);
        if self.shown_at.is_none() {
            self.node.set_visible(true);
        }
        if is_teleport(self.shown_at, position) {
            self.node.reset_physics_interpolation();
        }
        self.shown_at = Some(position);
    }

    fn hide(&mut self) {
        if self.shown_at.take().is_some() {
            self.node.set_visible(false);
        }
    }
}

/// Whether going from `previous` to `next` would be drawn as an impossible slide.
fn is_teleport(previous: Option<Vector3>, next: Vector3) -> bool {
    previous.is_none_or(|previous| previous.distance_to(next) > MAX_INTERPOLATED_STEP)
}

struct FighterVisual {
    root: Mover,
    body_material: Gd<StandardMaterial3D>,
    shown_color: Color,
    hitbox: Mover,
    hitbox_mesh: Gd<SphereMesh>,
    base_color: Color,
}

struct ProjectileVisual {
    mover: Mover,
    /// Kind and radius the mesh was last built for.
    shown_shape: Option<(ProjectileKind, f32)>,
    node: Gd<MeshInstance3D>,
    sphere: Gd<SphereMesh>,
    slab: Gd<BoxMesh>,
    material: Gd<StandardMaterial3D>,
}

/// Procedural greybox visual shell + combat oscilloscope HUD driven by `ArenaSimulation`.
pub struct ArenaVisuals {
    p1: FighterVisual,
    p2: FighterVisual,
    projectiles: [ProjectileVisual; MAX_ACTIVE_PROJECTILES],
    camera: Gd<Camera3D>,
    shown_eye: Option<Vector3>,
    hud_bars: HudBars,
    lab_label: Gd<RichTextLabel>,
}

impl ArenaVisuals {
    pub fn build_and_attach(parent: &mut Gd<Node3D>, cfg: &SimConfig) -> Self {
        let mut world_env = WorldEnvironment::new_alloc();
        let mut env = Environment::new_gd();
        let mut sky = Sky::new_gd();
        let sky_mat = ProceduralSkyMaterial::new_gd();
        sky.set_material(&sky_mat.upcast::<Material>());
        env.set_background(BgMode::SKY);
        env.set_sky(&sky);
        world_env.set_environment(&env);
        parent.add_child(&world_env.upcast::<Node>());

        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_rotation(Vector3::new(-0.95, 0.55, 0.0));
        sun.set_position(Vector3::new(0.0, 18.0, 0.0));
        sun.set_shadow(true);
        parent.add_child(&sun.upcast::<Node>());

        build_arena_geometry(parent, cfg.arena.radius);

        let p1 = build_fighter_visual(
            parent,
            cfg.fighter.pushbox_radius,
            cfg.fighter.pushbox_height,
            Color::from_rgb(0.20, 0.55, 0.95),
        );
        let p2 = build_fighter_visual(
            parent,
            cfg.fighter.pushbox_radius,
            cfg.fighter.pushbox_height,
            Color::from_rgb(0.90, 0.25, 0.25),
        );

        let projectiles = std::array::from_fn(|_| build_projectile_visual(parent));

        let mut camera = Camera3D::new_alloc();
        camera.set_fov(60.0);
        camera.set_current(true);
        parent.add_child(&camera.clone().upcast::<Node>());

        let mut canvas = CanvasLayer::new_alloc();
        let hud_bars = HudBars::build_and_attach(&mut canvas);
        let mut lab_label = RichTextLabel::new_alloc();
        lab_label.set_position(Vector2::new(16.0, HUD_BARS_BOTTOM));
        lab_label.set_size(Vector2::new(1220.0, 340.0));
        lab_label.set_use_bbcode(true);
        lab_label.set_autowrap_mode(AutowrapMode::OFF);
        lab_label.set_fit_content(true);
        lab_label.set_scroll_active(false);
        lab_label.add_theme_font_size_override("normal_font_size", 14);
        lab_label.add_theme_color_override("default_color", Color::from_rgb(0.96, 0.97, 0.99));
        canvas.add_child(&lab_label.clone().upcast::<Node>());
        parent.add_child(&canvas.upcast::<Node>());

        Self {
            p1,
            p2,
            projectiles,
            camera,
            shown_eye: None,
            hud_bars,
            lab_label,
        }
    }

    pub fn sync(
        &mut self,
        game: &MatchSimulation,
        paused: bool,
        p2_mode: P2ControlMode,
        matchup: MatchupPreset,
        last_event: &str,
    ) {
        let sim = game.arena();
        self.hud_bars.sync(game);
        sync_fighter(&mut self.p1, sim.p1());
        sync_fighter(&mut self.p2, sim.p2());

        let mut in_flight = sim.projectiles().iter();
        for visual in &mut self.projectiles {
            sync_projectile(visual, in_flight.next());
        }

        let cam = sim.camera();
        let eye = Vector3::new(cam.eye.x, cam.eye.y, cam.eye.z);
        let target = Vector3::new(cam.target.x, cam.target.y, cam.target.z);
        if (eye - target).length_squared() > 1e-4 {
            self.camera.look_at_from_position(eye, target);
            if is_teleport(self.shown_eye, eye) {
                self.camera.reset_physics_interpolation();
            }
            self.shown_eye = Some(eye);
        }

        if self.lab_label.is_visible() {
            let text = lab_text(sim, paused, p2_mode, matchup, last_event);
            self.lab_label.set_text(&text);
        }
    }

    /// Shows or hides the frame-data text without touching the bars.
    pub fn toggle_lab_text(&mut self) {
        let visible = self.lab_label.is_visible();
        self.lab_label.set_visible(!visible);
    }
}

fn lab_text(
    sim: &ArenaSimulation,
    paused: bool,
    p2_mode: P2ControlMode,
    matchup: MatchupPreset,
    last_event: &str,
) -> String {
    let mode_str = if paused {
        "[color=#ffcf5c]PAUSED (. = step 1f)[/color]"
    } else {
        "[color=#7ee787]RUNNING 60 Hz[/color]"
    };
    let adv_str = match sim.frame_meter().p1_advantage {
        Some(v) if v > 0 => format!("[color=#4ade80]+{v}[/color]"),
        Some(v) if v < 0 => format!("[color=#f87171]{v}[/color]"),
        Some(_) => "[color=#e5e7eb]0[/color]".to_owned(),
        None => "[color=#9ca3af]--[/color]".to_owned(),
    };

    let p1_track = render_frame_track(&sim.frame_meter().p1.ordered());
    let p2_track = render_frame_track(&sim.frame_meter().p2.ordered());
    let boost_hints = p1_boost_hints();

    format!(
        "[b]LAB[/b]\n\
             Tick: {} | {} | [F2] {} | [F3] [b]{}[/b] | Dist: {:.2}m | P1 Adv: {}\n\
             Last Event: [color=#fde68a]{}[/color]\n\
             P1 [{}] HP {:>4}/{} | CE [color=#38bdf8]{:>4}/{}[/color]{} | {:<20} | V-CD: {:>2}f\n\
             P2 [{}] HP {:>4}/{} | CE [color=#38bdf8]{:>4}/{}[/color]{} | {:<20} | V-CD: {:>2}f\n\
             \n\
             FM P1: {}\n\
             FM P2: {}\n\
             [color=#facc15]■[/color]Start [color=#ef4444]■[/color]Active [color=#22c55e]■[/color]Cancel [color=#3b82f6]■[/color]Recov [color=#fb923c]■[/color]Cast/Charge [color=#a855f7]■[/color]Block [color=#ec4899]■[/color]Stun [color=#ffffff]■[/color]Hitstop [color=#22d3ee]■[/color]Invuln\n\
             P1: WASD | Space Jump | Shift Dash | J Light | K Heavy (release at [color=#fb7185]BLACK[/color] = Flash) | L/E Guard/Vanish | Hold C + J/K (or clicks) Technique, then boost: {boost_hints}\n\
             FLASH: press attack once more right as a normal hit lands\n\
             P2(Manual): Arrows | Enter Jump | \\/O Dash | 7/N1 L | 8/N2 H | 9/N3 Guard | 0/N4 Technique (boost I>Y / P>U) | Lab: F1 Pause · . Step · F2 P2 · F3 Kits · F4 Restart · F5 Hide text",
        sim.tick().0,
        mode_str,
        p2_mode.label(),
        matchup.label(),
        sim.horizontal_distance(),
        adv_str,
        last_event,
        sim.p1().archetype.label(),
        sim.p1().hp,
        sim.p1().stats().max_hp,
        sim.p1().energy,
        sim.p1().stats().max_energy,
        format_effects(sim.p1()),
        format_action(sim.p1()),
        sim.p1().vanish_cooldown_ticks,
        sim.p2().archetype.label(),
        sim.p2().hp,
        sim.p2().stats().max_hp,
        sim.p2().energy,
        sim.p2().stats().max_energy,
        format_effects(sim.p2()),
        format_action(sim.p2()),
        sim.p2().vanish_cooldown_ticks,
        p1_track,
        p2_track,
    )
}

fn p1_boost_hints() -> String {
    FighterArchetype::ALL
        .iter()
        .map(|&arch| {
            let [first, second] = arch.boost_sequence();
            format!(
                "{} {}>{}",
                arch.label(),
                boost_key_label(first),
                boost_key_label(second)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_effects(fighter: &FighterState) -> String {
    let mut out = String::new();
    for effect in fighter.effects().iter() {
        let label = effect_spec(effect.id).label;
        let secs = f32::from(effect.ticks_left) / f32::from(SIMULATION_HZ);
        let _ = write!(out, " [color=#fb7185][b][{label} {secs:.1}s][/b][/color]");
    }
    out
}

fn build_arena_geometry(parent: &mut Gd<Node3D>, radius: f32) {
    let mut floor_mesh = CylinderMesh::new_gd();
    floor_mesh.set_top_radius(radius);
    floor_mesh.set_bottom_radius(radius);
    floor_mesh.set_height(0.2);

    let mut floor_mat = StandardMaterial3D::new_gd();
    floor_mat.set_albedo(Color::from_rgb(0.20, 0.22, 0.26));

    let mut floor = MeshInstance3D::new_alloc();
    floor.set_mesh(&floor_mesh.upcast::<Mesh>());
    floor.set_material_override(&floor_mat.upcast::<Material>());
    floor.set_position(Vector3::new(0.0, -0.1, 0.0));
    parent.add_child(&floor.upcast::<Node>());

    add_ring(parent, 6.0, 0.04, 0.015, Color::from_rgb(0.36, 0.40, 0.48));
    add_ring(parent, 12.0, 0.04, 0.015, Color::from_rgb(0.36, 0.40, 0.48));
    add_ring(
        parent,
        radius,
        0.14,
        0.08,
        Color::from_rgb(0.95, 0.45, 0.18),
    );
}

fn add_ring(parent: &mut Gd<Node3D>, radius: f32, thickness: f32, height: f32, color: Color) {
    let mut torus = TorusMesh::new_gd();
    torus.set_inner_radius((radius - thickness).max(0.05));
    torus.set_outer_radius(radius + thickness);

    let mut mat = StandardMaterial3D::new_gd();
    mat.set_albedo(color);

    let mut ring = MeshInstance3D::new_alloc();
    ring.set_mesh(&torus.upcast::<Mesh>());
    ring.set_material_override(&mat.upcast::<Material>());
    ring.set_position(Vector3::new(0.0, height, 0.0));
    parent.add_child(&ring.upcast::<Node>());
}

fn build_projectile_visual(parent: &mut Gd<Node3D>) -> ProjectileVisual {
    let sphere = SphereMesh::new_gd();
    let slab = BoxMesh::new_gd();

    let mut material = StandardMaterial3D::new_gd();
    material.set_transparency(Transparency::ALPHA);

    let mut node = MeshInstance3D::new_alloc();
    node.set_mesh(&sphere.clone().upcast::<Mesh>());
    node.set_material_override(&material.clone().upcast::<Material>());
    node.set_visible(false);
    parent.add_child(&node.clone().upcast::<Node>());

    ProjectileVisual {
        mover: Mover::new(node.clone().upcast()),
        shown_shape: None,
        node,
        sphere,
        slab,
        material,
    }
}

fn build_fighter_visual(
    parent: &mut Gd<Node3D>,
    radius: f32,
    height: f32,
    base_color: Color,
) -> FighterVisual {
    let mut root = Node3D::new_alloc();

    let mut capsule = CapsuleMesh::new_gd();
    capsule.set_radius(radius);
    capsule.set_height(height);

    let mut body_material = StandardMaterial3D::new_gd();
    body_material.set_albedo(base_color);

    let mut body = MeshInstance3D::new_alloc();
    body.set_mesh(&capsule.upcast::<Mesh>());
    body.set_material_override(&body_material.clone().upcast::<Material>());
    body.set_position(Vector3::new(0.0, height * 0.5, 0.0));
    root.add_child(&body.upcast::<Node>());

    let mut visor_mesh = BoxMesh::new_gd();
    visor_mesh.set_size(Vector3::new(0.42, 0.18, 0.24));

    let mut visor_mat = StandardMaterial3D::new_gd();
    visor_mat.set_albedo(Color::from_rgb(0.98, 0.98, 0.98));

    let mut visor = MeshInstance3D::new_alloc();
    visor.set_mesh(&visor_mesh.upcast::<Mesh>());
    visor.set_material_override(&visor_mat.upcast::<Material>());
    visor.set_position(Vector3::new(0.0, height * 0.77, -radius * 0.84));
    root.add_child(&visor.upcast::<Node>());

    parent.add_child(&root.clone().upcast::<Node>());

    let mut hitbox_mesh = SphereMesh::new_gd();
    hitbox_mesh.set_radius(0.5);
    hitbox_mesh.set_height(1.0);

    let mut hitbox_mat = StandardMaterial3D::new_gd();
    hitbox_mat.set_transparency(Transparency::ALPHA);
    hitbox_mat.set_albedo(Color::from_rgba(1.0, 0.18, 0.12, 0.55));

    let mut hitbox_node = MeshInstance3D::new_alloc();
    hitbox_node.set_mesh(&hitbox_mesh.clone().upcast::<Mesh>());
    hitbox_node.set_material_override(&hitbox_mat.upcast::<Material>());
    hitbox_node.set_visible(false);
    parent.add_child(&hitbox_node.clone().upcast::<Node>());

    FighterVisual {
        root: Mover::new(root),
        body_material,
        shown_color: base_color,
        hitbox: Mover::new(hitbox_node.upcast()),
        hitbox_mesh,
        base_color,
    }
}

/// Placeholder shapes: spheres for the Tactician, a flat slab for the Brawler.
fn sync_projectile(visual: &mut ProjectileVisual, projectile: Option<Projectile>) {
    let Some(projectile) = projectile else {
        visual.mover.hide();
        return;
    };
    let Projectile { kind, radius, .. } = projectile;
    if visual.shown_shape != Some((kind, radius)) {
        visual.shown_shape = Some((kind, radius));
        let (color, mesh) = match kind {
            ProjectileKind::GravityPull | ProjectileKind::Repulsor => {
                visual.sphere.set_radius(radius);
                visual.sphere.set_height(radius * 2.0);
                let color = if kind == ProjectileKind::GravityPull {
                    Color::from_rgba(0.25, 0.85, 0.40, 0.90)
                } else {
                    Color::from_rgba(1.00, 0.72, 0.15, 0.90)
                };
                (color, visual.sphere.clone().upcast::<Mesh>())
            }
            ProjectileKind::EchoSlab => {
                visual
                    .slab
                    .set_size(Vector3::new(radius * 2.0, radius * 0.6, radius * 1.2));
                (
                    Color::from_rgba(0.60, 0.35, 0.95, 0.90),
                    visual.slab.clone().upcast::<Mesh>(),
                )
            }
        };
        visual.node.set_mesh(&mesh);
        visual.material.set_albedo(color);
    }
    let yaw = (-projectile.velocity.x).atan2(-projectile.velocity.z);
    visual.node.set_rotation(Vector3::new(0.0, yaw, 0.0));
    visual.mover.move_to(Vector3::new(
        projectile.position.x,
        projectile.position.y,
        projectile.position.z,
    ));
}

fn sync_fighter(visual: &mut FighterVisual, state: &FighterState) {
    let yaw = (-state.facing.x).atan2(-state.facing.y);
    visual.root.node.set_rotation(Vector3::new(0.0, yaw, 0.0));
    visual.root.move_to(Vector3::new(
        state.position.x,
        state.position.y,
        state.position.z,
    ));

    let color = if state.hitstop_ticks > 0 {
        Color::from_rgb(1.0, 1.0, 1.0)
    } else {
        match state.action {
            ActionState::Locomotion(LocomotionState::GroundedFree) => {
                if state.pending_echo.is_some() {
                    Color::from_rgb(1.00, 0.62, 0.18)
                } else {
                    visual.base_color
                }
            }
            ActionState::Locomotion(LocomotionState::Sidestep { .. }) => {
                Color::from_rgb(0.15, 0.95, 0.95)
            }
            ActionState::Locomotion(LocomotionState::HomingDash { .. }) => {
                Color::from_rgb(1.00, 0.78, 0.15)
            }
            ActionState::Locomotion(LocomotionState::DashRecovery { .. }) => {
                Color::from_rgb(0.60, 0.35, 0.85)
            }
            ActionState::Locomotion(LocomotionState::Airborne { .. }) => {
                Color::from_rgb(0.35, 0.92, 0.55)
            }
            ActionState::Casting { .. } => Color::from_rgb(0.85, 0.80, 0.55),
            ActionState::ChargingHeavy { charge_ticks, .. } => {
                // Visual cue: capsule snaps black/crimson during exact Just-Frame Critical Flash window!
                if state.archetype.is_critical_flash_charge(charge_ticks) {
                    Color::from_rgb(0.08, 0.02, 0.05)
                } else {
                    Color::from_rgb(1.00, 0.55, 0.08)
                }
            }
            ActionState::Attacking {
                move_id,
                tick,
                critical_flash,
                ..
            } => {
                if critical_flash {
                    Color::from_rgb(0.10, 0.01, 0.04)
                } else if state.has_open_cancel_window() {
                    Color::from_rgb(0.15, 0.92, 0.42)
                } else {
                    let spec = move_spec(move_id);
                    if spec.is_active(tick) {
                        Color::from_rgb(0.98, 0.16, 0.16)
                    } else if spec.is_startup(tick) {
                        Color::from_rgb(0.98, 0.85, 0.18)
                    } else {
                        Color::from_rgb(0.15, 0.25, 0.65)
                    }
                }
            }
            ActionState::Guarding { .. } => Color::from_rgb(0.65, 0.30, 0.92),
            ActionState::Vanish { .. } => Color::from_rgb(0.75, 0.98, 1.00),
            ActionState::Hitstun { .. } => {
                if state.pending_echo.is_some() {
                    Color::from_rgb(1.00, 0.48, 0.14)
                } else {
                    Color::from_rgb(0.95, 0.22, 0.72)
                }
            }
            ActionState::Knockdown { .. } => Color::from_rgb(0.45, 0.48, 0.55),
            ActionState::KnockedOut => Color::from_rgb(0.18, 0.18, 0.20),
        }
    };
    if visual.shown_color != color {
        visual.shown_color = color;
        visual.body_material.set_albedo(color);
    }

    if let Some(hitbox) = state.active_hitbox() {
        visual.hitbox_mesh.set_radius(hitbox.radius);
        visual.hitbox_mesh.set_height(hitbox.radius * 2.0);
        visual.hitbox.move_to(Vector3::new(
            hitbox.center.x,
            hitbox.center.y,
            hitbox.center.z,
        ));
    } else {
        visual.hitbox.hide();
    }
}

fn render_frame_track(cells: &[FrameStateKind]) -> String {
    let mut out = String::with_capacity(cells.len() * 26);
    for state in cells {
        let (hex, ch) = match state {
            FrameStateKind::Neutral => ("4b5563", "·"),
            FrameStateKind::Movement => ("38bdf8", "■"),
            FrameStateKind::Charge => ("fb923c", "■"),
            FrameStateKind::Startup => ("facc15", "■"),
            FrameStateKind::Active => ("ef4444", "■"),
            FrameStateKind::CancelWindow => ("22c55e", "■"),
            FrameStateKind::Recovery => ("3b82f6", "■"),
            FrameStateKind::Guard => ("c084fc", "■"),
            FrameStateKind::Blockstun => ("9333ea", "■"),
            FrameStateKind::Hitstun => ("ec4899", "■"),
            FrameStateKind::Invulnerable => ("22d3ee", "■"),
            FrameStateKind::Hitstop => ("ffffff", "■"),
        };
        let _ = write!(out, "[color=#{hex}]{ch}[/color]");
    }
    out
}

fn format_action(fighter: &FighterState) -> String {
    match fighter.action {
        ActionState::Locomotion(LocomotionState::GroundedFree) => "Neutral".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Left,
            ..
        }) => "Sidestep(L)".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Right,
            ..
        }) => "Sidestep(R)".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Back,
            ..
        }) => "Backstep".to_owned(),
        ActionState::Locomotion(LocomotionState::HomingDash { .. }) => "HomingDash".to_owned(),
        ActionState::Locomotion(LocomotionState::DashRecovery { .. }) => "DashRecov".to_owned(),
        ActionState::Locomotion(LocomotionState::Airborne { .. }) => "Airborne".to_owned(),
        ActionState::Casting {
            move_id,
            tick,
            progress,
        } => {
            let prompt = fighter
                .expected_boost()
                .map_or("", |key| boost_key_label(key));
            format!(
                "Cast {} {tick}f {} [b]{prompt}[/b]",
                move_id.label(),
                progress.power.label()
            )
        }
        ActionState::ChargingHeavy {
            move_id,
            charge_ticks,
        } => format!("Charge {}({}f)", move_id.label(), charge_ticks),
        ActionState::Attacking {
            move_id,
            tick,
            critical_flash: true,
            ..
        } => format!("FLASH! {} f{}", move_id.label(), tick),
        ActionState::Attacking { move_id, tick, .. } => format!("{} f{}", move_id.label(), tick),
        ActionState::Guarding { blockstun_ticks: 0 } => "Guard".to_owned(),
        ActionState::Guarding { blockstun_ticks } => format!("Blockstun({blockstun_ticks}f)"),
        ActionState::Vanish { ticks_left } => format!("Vanish({ticks_left}f)"),
        ActionState::Hitstun { ticks_left, .. } => format!("Hitstun({ticks_left}f)"),
        ActionState::Knockdown { ticks_left } => format!("Knockdown({ticks_left}f)"),
        ActionState::KnockedOut => "KO".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_boost_hints_lists_every_fighter_and_its_keys() {
        let hints = p1_boost_hints();
        for arch in FighterArchetype::ALL {
            let [first, second] = arch.boost_sequence();
            let entry = format!(
                "{} {}>{}",
                arch.label(),
                boost_key_label(first),
                boost_key_label(second)
            );
            assert!(hints.contains(&entry), "missing {entry} in {hints}");
        }
    }

    #[test]
    fn only_jumps_no_fighter_could_run_count_as_teleports() {
        let origin = Vector3::ZERO;
        let fastest_step = Vector3::new(25.0 / 60.0, 0.0, 0.0);
        assert!(!is_teleport(Some(origin), fastest_step));
        assert!(is_teleport(Some(origin), Vector3::new(0.0, 0.0, 2.7)));
        assert!(is_teleport(None, origin));
    }

    #[test]
    fn format_effects_renders_empty_and_active_badges() {
        let mut fighter = *ArenaSimulation::default_duel().p1();
        assert!(format_effects(&fighter).is_empty());

        fighter.apply_effect(combat_core::EffectId::Zone);
        assert_eq!(
            format_effects(&fighter),
            " [color=#fb7185][b][ZONE 10.0s][/b][/color]"
        );
    }
}
