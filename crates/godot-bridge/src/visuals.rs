use combat_core::{
    ActionState, ArenaSimulation, Consequence, FighterState, LocomotionState,
    MAX_ACTIVE_PROJECTILES, Projectile, ProjectileShape, ProjectileSpec, Reaction, SimConfig,
    move_spec,
};
use godot::classes::base_material_3d::Transparency;
use godot::classes::environment::BgMode;
use godot::classes::{
    BoxMesh, Camera3D, CapsuleMesh, CylinderMesh, DirectionalLight3D, Environment, Material, Mesh,
    MeshInstance3D, Node, Node3D, ProceduralSkyMaterial, Sky, SphereMesh, StandardMaterial3D,
    TorusMesh, WorldEnvironment,
};
use godot::prelude::*;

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
    /// Shape, color, and radius the mesh was last built for.
    shown_shape: Option<(ProjectileShape, Color, f32)>,
    node: Gd<MeshInstance3D>,
    sphere: Gd<SphereMesh>,
    slab: Gd<BoxMesh>,
    material: Gd<StandardMaterial3D>,
}

/// Procedural greybox 3D arena shell driven by `ArenaSimulation`.
pub struct ArenaVisuals {
    p1: FighterVisual,
    p2: FighterVisual,
    projectiles: [ProjectileVisual; MAX_ACTIVE_PROJECTILES],
    camera: Gd<Camera3D>,
    shown_eye: Option<Vector3>,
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

        Self {
            p1,
            p2,
            projectiles,
            camera,
            shown_eye: None,
        }
    }

    pub fn sync(&mut self, sim: &ArenaSimulation) {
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
    }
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

/// Placeholder color derived from what the projectile does: pulls green, plants violet, else amber.
fn projectile_color(spec: &ProjectileSpec) -> Color {
    let pulls = matches!(spec.on_hit.reaction, Reaction::Stun { push, .. } if push < 0.0);
    let plants = spec
        .on_hit
        .then
        .iter()
        .any(|c| matches!(c, Consequence::Plant { .. }));
    if pulls {
        Color::from_rgba(0.25, 0.85, 0.40, 0.90)
    } else if plants {
        Color::from_rgba(0.60, 0.35, 0.95, 0.90)
    } else {
        Color::from_rgba(1.00, 0.72, 0.15, 0.90)
    }
}

/// Placeholder mesh comes from `ProjectileShape`; color comes from projectile behavior.
fn sync_projectile(visual: &mut ProjectileVisual, projectile: Option<Projectile>) {
    let Some(projectile) = projectile else {
        visual.mover.hide();
        return;
    };
    let Projectile { spec, radius, .. } = projectile;
    let color = projectile_color(spec);
    let shape = spec.shape;
    if visual.shown_shape != Some((shape, color, radius)) {
        visual.shown_shape = Some((shape, color, radius));
        let mesh = match shape {
            ProjectileShape::Orb => {
                visual.sphere.set_radius(radius);
                visual.sphere.set_height(radius * 2.0);
                visual.sphere.clone().upcast::<Mesh>()
            }
            ProjectileShape::Slab => {
                visual
                    .slab
                    .set_size(Vector3::new(radius * 2.0, radius * 0.6, radius * 1.2));
                visual.slab.clone().upcast::<Mesh>()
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
                if state.has_planted_impact() {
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
                if state.archetype.is_perfect_hit_charge(charge_ticks) {
                    Color::from_rgb(0.80, 0.25, 1.00)
                } else {
                    Color::from_rgb(1.00, 0.55, 0.08)
                }
            }
            ActionState::Attacking {
                move_id,
                tick,
                perfect_hit,
                ..
            } => {
                if perfect_hit {
                    Color::from_rgb(0.62, 0.12, 0.95)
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
                if state.has_planted_impact() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projectile_color_comes_from_behavior_not_names() {
        use combat_core::{HitstunKind, Impact};

        static PULL_IMPACT: Impact = Impact {
            reaction: Reaction::Stun {
                kind: HitstunKind::Pulled,
                ticks: 20,
                push: -10.0,
                lift: 1.0,
            },
            ..Impact::DEFAULT
        };
        static DETONATION: Impact = Impact::DEFAULT;
        static PLANT_IMPACT: Impact = Impact {
            then: &[Consequence::Plant {
                after: 10,
                impact: &DETONATION,
            }],
            ..Impact::DEFAULT
        };
        static PLAIN_IMPACT: Impact = Impact {
            reaction: Reaction::Stun {
                kind: HitstunKind::HeavyKnockback,
                ticks: 20,
                push: 12.0,
                lift: 2.0,
            },
            ..Impact::DEFAULT
        };

        let make = |on_hit: &'static Impact| ProjectileSpec {
            shape: ProjectileShape::Orb,
            speed: 15.0,
            homing_deg_per_tick: 0.0,
            radius: 0.5,
            lifetime_ticks: 30,
            on_hit,
        };
        assert_eq!(
            projectile_color(&make(&PULL_IMPACT)),
            Color::from_rgba(0.25, 0.85, 0.40, 0.90)
        );
        assert_eq!(
            projectile_color(&make(&PLANT_IMPACT)),
            Color::from_rgba(0.60, 0.35, 0.95, 0.90)
        );
        assert_eq!(
            projectile_color(&make(&PLAIN_IMPACT)),
            Color::from_rgba(1.00, 0.72, 0.15, 0.90)
        );
    }

    #[test]
    fn only_jumps_no_fighter_could_run_count_as_teleports() {
        let origin = Vector3::ZERO;
        let fastest_step = Vector3::new(25.0 / 60.0, 0.0, 0.0);
        assert!(!is_teleport(Some(origin), fastest_step));
        assert!(is_teleport(Some(origin), Vector3::new(0.0, 0.0, 2.7)));
        assert!(is_teleport(None, origin));
    }
}
