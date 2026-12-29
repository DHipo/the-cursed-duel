use combat_core::{ArenaSimulation, FighterState, LocomotionState, SimConfig, StepDirection};
use godot::classes::environment::BgMode;
use godot::classes::{
    BoxMesh, Camera3D, CanvasLayer, CapsuleMesh, CylinderMesh, DirectionalLight3D, Environment,
    Label, Material, Mesh, MeshInstance3D, Node, Node3D, ProceduralSkyMaterial, Sky,
    StandardMaterial3D, TorusMesh, WorldEnvironment,
};
use godot::prelude::*;

struct FighterVisual {
    root: Gd<Node3D>,
    body_material: Gd<StandardMaterial3D>,
    base_color: Color,
}

/// Procedural greybox visual shell driven exclusively by `combat_core::ArenaSimulation`.
pub struct ArenaVisuals {
    p1: FighterVisual,
    p2: FighterVisual,
    camera: Gd<Camera3D>,
    hud_label: Gd<Label>,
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

        let mut camera = Camera3D::new_alloc();
        camera.set_fov(60.0);
        camera.set_current(true);
        parent.add_child(&camera.clone().upcast::<Node>());

        let mut canvas = CanvasLayer::new_alloc();
        let mut hud_label = Label::new_alloc();
        hud_label.set_position(Vector2::new(16.0, 14.0));
        hud_label.add_theme_font_size_override("font_size", 15);
        hud_label.add_theme_color_override("font_color", Color::from_rgb(0.96, 0.97, 0.99));
        canvas.add_child(&hud_label.clone().upcast::<Node>());
        parent.add_child(&canvas.upcast::<Node>());

        Self {
            p1,
            p2,
            camera,
            hud_label,
        }
    }

    pub fn sync(&mut self, sim: &ArenaSimulation, paused: bool) {
        sync_fighter(&mut self.p1, sim.p1());
        sync_fighter(&mut self.p2, sim.p2());

        let cam = sim.camera();
        let eye = Vector3::new(cam.eye.x, cam.eye.y, cam.eye.z);
        let target = Vector3::new(cam.target.x, cam.target.y, cam.target.z);
        if (eye - target).length_squared() > 1e-4 {
            self.camera.look_at_from_position(eye, target);
        }

        let cam_r = (cam.eye.x * cam.eye.x + cam.eye.z * cam.eye.z).sqrt();
        let mode_str = if paused {
            "PAUSED (press . to step 1f)"
        } else {
            "RUNNING (60 Hz fixed)"
        };

        let hud_text = format!(
            "THE JJK — Stage 1.1 Greybox Arena\n\
             Tick: {} | Mode: {}\n\
             XZ Distance: {:.2} m | Cam Radius: {:.2} / {:.2} m\n\
             P1: {:<18} | pos ({:+.2}, {:.2}, {:+.2})\n\
             P2: {:<18} | pos ({:+.2}, {:.2}, {:+.2})\n\
             \n\
             P1: WASD (lock-on) | Space Jump | Shift Dash/Step | Pad0\n\
             P2: Arrows/IJKL | Enter/U Jump | O Dash/Step | Pad1\n\
             Lab: F1 Pause | . Step 1 Tick | R Reset Arena",
            sim.tick().0,
            mode_str,
            sim.horizontal_distance(),
            cam_r,
            sim.config().arena.radius - sim.config().camera.wall_margin,
            format_locomotion(sim.p1().locomotion),
            sim.p1().position.x,
            sim.p1().position.y,
            sim.p1().position.z,
            format_locomotion(sim.p2().locomotion),
            sim.p2().position.x,
            sim.p2().position.y,
            sim.p2().position.z,
        );
        self.hud_label.set_text(&hud_text);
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
    // Local -Z is forward in Godot 4 right-handed coordinates.
    visor.set_position(Vector3::new(0.0, height * 0.77, -radius * 0.84));
    root.add_child(&visor.upcast::<Node>());

    parent.add_child(&root.clone().upcast::<Node>());

    FighterVisual {
        root,
        body_material,
        base_color,
    }
}

fn sync_fighter(visual: &mut FighterVisual, state: &FighterState) {
    visual.root.set_position(Vector3::new(
        state.position.x,
        state.position.y,
        state.position.z,
    ));
    // Align Godot local -Z forward with the simulation facing vector (x, z).
    let yaw = (-state.facing.x).atan2(-state.facing.y);
    visual.root.set_rotation(Vector3::new(0.0, yaw, 0.0));

    let color = match state.locomotion {
        LocomotionState::GroundedFree => visual.base_color,
        LocomotionState::Sidestep { .. } => Color::from_rgb(0.15, 0.95, 0.95),
        LocomotionState::HomingDash { .. } => Color::from_rgb(1.00, 0.78, 0.15),
        LocomotionState::DashRecovery { .. } => Color::from_rgb(0.60, 0.35, 0.85),
        LocomotionState::Airborne { .. } => Color::from_rgb(0.35, 0.92, 0.55),
    };
    visual.body_material.set_albedo(color);
}

fn format_locomotion(state: LocomotionState) -> &'static str {
    match state {
        LocomotionState::GroundedFree => "GroundedFree",
        LocomotionState::Sidestep {
            dir: StepDirection::Left,
            ..
        } => "Sidestep(L)",
        LocomotionState::Sidestep {
            dir: StepDirection::Right,
            ..
        } => "Sidestep(R)",
        LocomotionState::Sidestep {
            dir: StepDirection::Back,
            ..
        } => "Backstep",
        LocomotionState::HomingDash { .. } => "HomingDash",
        LocomotionState::DashRecovery { .. } => "DashRecovery",
        LocomotionState::Airborne { .. } => "Airborne",
    }
}
