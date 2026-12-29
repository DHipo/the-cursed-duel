//! Pure control-sheet builder derived from `FighterSpec` and `input_poller` binding tables.

use combat_core::{BoostKeys, ButtonMask, FighterSpec, TechniqueRoute, move_spec};
use godot::global::Key;

use super::text;
use crate::input_poller::{
    Buttons, MoveDir, SideBindings, boost_button, joy_axis_display_label, joy_button_display_label,
    key_display_label, mouse_display_label,
};

/// Fixed non-technique actions listed for every human-controlled fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAction {
    Move,
    Jump,
    Dash,
    Light,
    Heavy,
    GuardVanish,
}

impl ControlAction {
    pub const ALL: [Self; 6] = [
        Self::Move,
        Self::Jump,
        Self::Dash,
        Self::Light,
        Self::Heavy,
        Self::GuardVanish,
    ];
}

/// One displayed control line on the pause screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRow {
    pub action: String,
    pub keys: String,
    pub cost: Option<u16>,
}

/// Complete control table for one human-controlled side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideControls {
    pub basic: Vec<ControlRow>,
    pub techniques: Vec<ControlRow>,
    pub boost: ControlRow,
}

#[cfg(test)]
impl SideControls {
    pub fn all_rows(&self) -> impl Iterator<Item = &ControlRow> {
        self.basic
            .iter()
            .chain(self.techniques.iter())
            .chain(std::iter::once(&self.boost))
    }
}

/// Builds every control row for `spec` from `bindings` (zero Godot runtime calls).
#[must_use]
pub fn controls_for(spec: &FighterSpec, bindings: SideBindings<'_>) -> SideControls {
    let basic = ControlAction::ALL
        .iter()
        .map(|&action| ControlRow {
            action: text::control_action(action).to_owned(),
            keys: format_action_keys(action, bindings),
            cost: None,
        })
        .collect();

    let techniques = spec
        .ground_techniques
        .iter()
        .map(|&route| {
            let move_data = move_spec(route.move_id);
            ControlRow {
                action: move_data.label.to_owned(),
                keys: format_technique_keys(route, bindings),
                cost: Some(move_data.energy_cost),
            }
        })
        .collect();

    let boost = ControlRow {
        action: text::control_boost_action().to_owned(),
        keys: format_boost_keys(spec.boost_sequence, bindings),
        cost: None,
    };

    SideControls {
        basic,
        techniques,
        boost,
    }
}

fn format_action_keys(action: ControlAction, bindings: SideBindings<'_>) -> String {
    match action {
        ControlAction::Move => format_move_keys(bindings),
        ControlAction::Jump => format_button_keys(Buttons::JUMP, bindings),
        ControlAction::Dash => format_button_keys(Buttons::DASH, bindings),
        ControlAction::Light => format_button_keys(Buttons::LIGHT, bindings),
        ControlAction::Heavy => format_button_keys(Buttons::HEAVY, bindings),
        ControlAction::GuardVanish => format_button_keys(Buttons::GUARD, bindings),
    }
}

fn format_move_keys(bindings: SideBindings<'_>) -> String {
    let find_dir = |dir: MoveDir| {
        bindings
            .move_keys
            .iter()
            .find(|&&(_, d)| d == dir)
            .map(|&(k, _)| k)
    };
    let ordered = [
        find_dir(MoveDir::Forward),
        find_dir(MoveDir::Left),
        find_dir(MoveDir::Back),
        find_dir(MoveDir::Right),
    ];
    let kb = match ordered {
        [
            Some(Key::UP),
            Some(Key::LEFT),
            Some(Key::DOWN),
            Some(Key::RIGHT),
        ] => text::arrows_label().to_owned(),
        [Some(f), Some(l), Some(b), Some(r)]
            if [f, l, b, r]
                .iter()
                .all(|&k| key_display_label(k).len() == 1 && key_display_label(k).is_ascii()) =>
        {
            format!(
                "{}{}{}{}",
                key_display_label(f),
                key_display_label(l),
                key_display_label(b),
                key_display_label(r)
            )
        }
        _ => ordered
            .into_iter()
            .flatten()
            .map(key_display_label)
            .collect::<Vec<_>>()
            .join(" / "),
    };
    with_pad_part(
        kb,
        bindings.pad_connected.then_some(text::left_stick_label()),
    )
}

fn format_button_keys(target: Buttons, bindings: SideBindings<'_>) -> String {
    let mut kb_parts: Vec<&'static str> = bindings
        .keys
        .iter()
        .filter(|&&(_, b)| b == target)
        .map(|&(k, _)| key_display_label(k))
        .collect();
    kb_parts.extend(
        bindings
            .mouse
            .iter()
            .filter(|&&(_, b)| b == target)
            .map(|&(m, _)| mouse_display_label(m)),
    );
    let kb = kb_parts.join(" / ");
    let pad = if bindings.pad_connected {
        let pad_parts: Vec<&'static str> = bindings
            .pad_buttons
            .iter()
            .filter(|&&(_, b)| b == target)
            .map(|&(btn, _)| joy_button_display_label(btn))
            .collect();
        (!pad_parts.is_empty()).then(|| pad_parts.join(" / "))
    } else {
        None
    };
    with_pad_part(kb, pad.as_deref())
}

fn format_technique_keys(route: TechniqueRoute, bindings: SideBindings<'_>) -> String {
    let Some(action_btn) = button_mask_to_button(route.button) else {
        return "?".to_owned();
    };
    let dir_part = route.direction.map(text::direction_label);

    let kb = first_key_label(bindings.keys, Buttons::TECHNIQUE)
        .zip(first_key_label(bindings.keys, action_btn))
        .map_or_else(
            || "?".to_owned(),
            |(tech, act)| join_combo(tech, dir_part, act),
        );

    let pad = if bindings.pad_connected {
        let tech = joy_axis_display_label(bindings.pad_technique_axis);
        first_pad_label(bindings.pad_buttons, action_btn).map(|act| join_combo(tech, dir_part, act))
    } else {
        None
    };
    with_pad_part(kb, pad.as_deref())
}

fn format_boost_keys(sequence: [BoostKeys; 2], bindings: SideBindings<'_>) -> String {
    let kb_pair = sequence.map(|boost| {
        boost_button(boost)
            .and_then(|btn| first_key_label(bindings.keys, btn))
            .unwrap_or("?")
    });
    let kb = format!("{} → {}", kb_pair[0], kb_pair[1]);

    let pad = if bindings.pad_connected {
        let pad_pair = sequence.map(|boost| {
            boost_button(boost).and_then(|btn| first_pad_label(bindings.pad_buttons, btn))
        });
        match pad_pair {
            [Some(first), Some(second)] => {
                let compact_second = second.strip_prefix("Cruceta ").unwrap_or(second);
                Some(format!("{first} → {compact_second}"))
            }
            _ => None,
        }
    } else {
        None
    };
    with_pad_part(kb, pad.as_deref())
}

fn join_combo(modifier: &str, dir: Option<&str>, action: &str) -> String {
    match dir {
        Some(direction) => format!("{modifier} + {direction} + {action}"),
        None => format!("{modifier} + {action}"),
    }
}

fn with_pad_part(kb: String, pad: Option<&str>) -> String {
    match pad {
        Some(pad_text) if !pad_text.is_empty() => format!("{kb}  ·  {pad_text}"),
        _ => kb,
    }
}

fn first_key_label(bindings: &[(Key, Buttons)], target: Buttons) -> Option<&'static str> {
    bindings
        .iter()
        .find(|&&(_, b)| b == target)
        .map(|&(k, _)| key_display_label(k))
}

fn first_pad_label(
    bindings: &[(godot::global::JoyButton, Buttons)],
    target: Buttons,
) -> Option<&'static str> {
    bindings
        .iter()
        .find(|&&(_, b)| b == target)
        .map(|&(btn, _)| joy_button_display_label(btn))
}

const fn button_mask_to_button(mask: ButtonMask) -> Option<Buttons> {
    if mask.contains(ButtonMask::LIGHT) {
        Some(Buttons::LIGHT)
    } else if mask.contains(ButtonMask::HEAVY) {
        Some(Buttons::HEAVY)
    } else if mask.contains(ButtonMask::GUARD) {
        Some(Buttons::GUARD)
    } else if mask.contains(ButtonMask::DASH) {
        Some(Buttons::DASH)
    } else if mask.contains(ButtonMask::JUMP) {
        Some(Buttons::JUMP)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{
        AiProfile, BoostKeys, ButtonMask, DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS,
        FighterArchetype, FighterSlot, FighterStats, MoveId, PowerTier, RelDir, TechniqueRoute,
        TickWindow, fighter_spec, move_spec,
    };
    use godot::global::{JoyButton, Key, MouseButton};

    use super::*;
    use crate::input_poller::{
        Buttons, MoveDir, P1_KEYS, P1_MOUSE, P1_MOVE_KEYS, PAD_BUTTONS, PAD_TECHNIQUE_AXIS,
        bindings_for,
    };

    const SIX_ROUTES: [TechniqueRoute; 6] = [
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: Some(RelDir::Away),
            button: ButtonMask::HEAVY,
            move_id: MoveId::RepulsorBlast,
        },
        TechniqueRoute {
            direction: Some(RelDir::Left),
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
        TechniqueRoute {
            direction: Some(RelDir::Right),
            button: ButtonMask::LIGHT,
            move_id: MoveId::GravityPullOrb,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
    ];

    const SIX_TECH_SPEC: FighterSpec = FighterSpec {
        label: "Six Route Tester",
        stats: FighterStats {
            power: PowerTier::Standard,
            max_hp: 1000,
            damage_percent: 100,
            speed_percent: 100,
            max_energy: 1000,
            starting_energy: 300,
            energy_regen: 4,
        },
        homing_dash_speed_scale: 1.0,
        sidestep_speed_scale: 1.0,
        critical_flash_charge: TickWindow { start: 20, end: 22 },
        boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_B],
        ground_techniques: &SIX_ROUTES,
        ground_starters: &DEFAULT_GROUND_STARTERS,
        air_starters: &DEFAULT_AIR_STARTERS,
        combo_overrides: &[],
        ai_profile: AiProfile {
            preferred_distance: 3.0,
            aggression: 50,
            technique: 50,
            retreat: 50,
            risk: 50,
        },
    };

    #[test]
    fn real_fighters_list_every_action_technique_and_boost_with_keys() {
        for arch in FighterArchetype::ALL {
            let spec = fighter_spec(arch);
            for slot in [FighterSlot::P1, FighterSlot::P2] {
                for pad in [false, true] {
                    let sheet = controls_for(spec, bindings_for(slot, pad));
                    assert_eq!(sheet.basic.len(), ControlAction::ALL.len());
                    assert_eq!(sheet.techniques.len(), spec.ground_techniques.len());
                    for row in sheet.all_rows() {
                        assert!(!row.action.is_empty(), "empty action for {arch:?} {slot:?}");
                        assert!(
                            !row.keys.is_empty() && !row.keys.contains('?'),
                            "invalid keys '{}' for action '{}'",
                            row.keys,
                            row.action
                        );
                    }
                    for (route, row) in spec.ground_techniques.iter().zip(sheet.techniques.iter()) {
                        let expected_move = move_spec(route.move_id);
                        assert_eq!(row.action, expected_move.label);
                        assert_eq!(row.cost, Some(expected_move.energy_cost));
                    }
                }
            }
        }
    }

    #[test]
    fn brawler_and_tactician_p1_keyboard_and_gamepad_labels_match_tables() {
        let brawler = fighter_spec(FighterArchetype::VesselBrawler);
        let kb = controls_for(brawler, bindings_for(FighterSlot::P1, false));
        assert_eq!(kb.basic[0].keys, "WASD");
        assert_eq!(kb.basic[1].keys, "Espacio");
        assert_eq!(kb.basic[2].keys, "Shift");
        assert_eq!(kb.basic[3].keys, "J / Clic izq.");
        assert_eq!(kb.basic[4].keys, "K / Clic der.");
        assert_eq!(kb.basic[5].keys, "L / E");
        assert_eq!(kb.techniques[0].keys, "C + K");
        assert_eq!(kb.techniques[1].keys, "C + J");
        assert_eq!(kb.boost.keys, "X → G");
        assert!(!kb.basic[0].keys.contains("Stick"));

        let with_pad = controls_for(brawler, bindings_for(FighterSlot::P1, true));
        assert!(with_pad.basic[0].keys.contains("Stick izq."));
        assert!(with_pad.techniques[0].keys.contains("LT + Y"));
        assert!(with_pad.boost.keys.contains("Cruceta izq."));

        let tactician = fighter_spec(FighterArchetype::ArcaneZoner);
        let p2_kb = controls_for(tactician, bindings_for(FighterSlot::P2, false));
        assert_eq!(p2_kb.basic[0].keys, "Flechas");
        assert_eq!(p2_kb.techniques[0].keys, "0 + 8");
        assert_eq!(p2_kb.techniques[1].keys, "0 + 7");
        assert_eq!(p2_kb.boost.keys, "I → Y");
    }

    #[test]
    fn custom_six_route_fighter_includes_directional_techniques_and_costs() {
        let sheet = controls_for(&SIX_TECH_SPEC, bindings_for(FighterSlot::P1, false));
        assert_eq!(sheet.techniques.len(), 6);
        assert_eq!(sheet.techniques[0].keys, "C + adelante + K");
        assert_eq!(sheet.techniques[1].keys, "C + atrás + K");
        assert_eq!(sheet.techniques[2].keys, "C + izquierda + J");
        assert_eq!(sheet.techniques[3].keys, "C + derecha + J");
        assert_eq!(sheet.techniques[4].keys, "C + K");
        assert_eq!(sheet.techniques[5].keys, "C + J");
        assert_eq!(sheet.boost.keys, "Q → G");

        let with_pad = controls_for(&SIX_TECH_SPEC, bindings_for(FighterSlot::P1, true));
        assert!(with_pad.techniques[0].keys.contains("LT + adelante + Y"));
    }

    #[test]
    fn changing_a_binding_table_entry_changes_the_control_row() {
        let spec = fighter_spec(FighterArchetype::VesselBrawler);
        let original = controls_for(spec, bindings_for(FighterSlot::P1, true));

        let mut custom_move = P1_MOVE_KEYS;
        custom_move[0] = (Key::I, MoveDir::Forward);
        let mut custom_keys = P1_KEYS;
        custom_keys[2] = (Key::H, Buttons::LIGHT);
        custom_keys[6] = (Key::V, Buttons::TECHNIQUE);
        custom_keys[8] = (Key::Z, Buttons::NEAR_B);
        let mut custom_mouse = P1_MOUSE;
        custom_mouse[0] = (MouseButton::MIDDLE, Buttons::LIGHT);
        let mut custom_pad = PAD_BUTTONS;
        custom_pad[0] = (JoyButton::B, Buttons::JUMP);

        let modified = controls_for(
            spec,
            SideBindings {
                move_keys: &custom_move,
                keys: &custom_keys,
                mouse: &custom_mouse,
                pad_buttons: &custom_pad,
                pad_technique_axis: PAD_TECHNIQUE_AXIS,
                pad_connected: true,
            },
        );

        assert_ne!(modified.basic[0].keys, original.basic[0].keys);
        assert!(modified.basic[0].keys.contains("IASD"));
        assert_ne!(modified.basic[1].keys, original.basic[1].keys);
        assert_ne!(modified.basic[3].keys, original.basic[3].keys);
        assert!(modified.basic[3].keys.contains("H / Clic med."));
        assert_ne!(modified.techniques[0].keys, original.techniques[0].keys);
        assert!(modified.techniques[0].keys.starts_with("V + K"));
        assert_ne!(modified.boost.keys, original.boost.keys);
        assert!(modified.boost.keys.starts_with("Z → G"));
    }
}
