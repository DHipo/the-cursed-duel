//! Every visible Spanish string and formatter for the fight screen.

use combat_core::{
    ActionState, AiLevel, CastPower, CombatEvent, EffectId, FighterSlot, FighterState,
    FrameStateKind, LocomotionState, MatchupOutlook, PowerTier, RelDir, RoundEnd, SIMULATION_HZ,
    StepDirection, VANISH_ENERGY_COST,
};

use super::controls::ControlAction;
use super::lab::LabEvent;
use super::match_over::MatchOverMenuItem;
use super::model::{AnnouncementModel, CalloutKind, EffectModel, NoticeKind, RoundWinner};
use super::pause::PauseMenuItem;
use super::select::{ChoosingPrompt, SideStatus};
use crate::input_poller::{P2ControlMode, boost_key_label};

#[must_use]
pub const fn side_tag(slot: FighterSlot) -> &'static str {
    match slot {
        FighterSlot::P1 => "J1",
        FighterSlot::P2 => "J2",
    }
}

#[must_use]
pub fn fighter_panel_name(slot: FighterSlot, name: &str) -> String {
    format!("{} · {name}", side_tag(slot))
}

#[must_use]
pub const fn effect_name(id: EffectId) -> &'static str {
    match id {
        EffectId::Zone => "ZONA",
    }
}

#[must_use]
pub fn effect(effect: EffectModel) -> String {
    format!(
        "{} {}.{} s",
        effect_name(effect.id),
        effect.tenths_left / 10,
        effect.tenths_left % 10
    )
}

#[must_use]
pub fn combo_hits(hits: u16) -> String {
    format!("{hits} GOLPES")
}

#[must_use]
pub const fn callout(kind: CalloutKind) -> &'static str {
    match kind {
        CalloutKind::CriticalFlash => "DESTELLO CRÍTICO",
        CalloutKind::GuardBroken => "GUARDIA ROTA",
        CalloutKind::InsufficientEnergy => "SIN ENERGÍA",
        CalloutKind::TechniqueBoosted => "TÉCNICA POTENCIADA",
        CalloutKind::FullPower => "POTENCIA MÁXIMA",
        CalloutKind::BoostMissed => "FALLASTE EL POTENCIADO",
        CalloutKind::Vanish => "ESQUIVE",
        CalloutKind::WallSlam => "CHOQUE CONTRA EL MURO",
    }
}

#[must_use]
pub fn announcement(announcement: AnnouncementModel) -> String {
    match announcement {
        AnnouncementModel::Paused => "PAUSA".to_owned(),
        AnnouncementModel::RoundIntro(round) => format!("RONDA {round}"),
        AnnouncementModel::Fight => "¡PELEEN!".to_owned(),
        AnnouncementModel::RoundOver { end, winner } => {
            let reason = match end {
                RoundEnd::KnockOut => "KO",
                RoundEnd::TimeUp => "TIEMPO",
            };
            match winner {
                RoundWinner::Fighter { slot, archetype } => {
                    format!(
                        "{reason}  ·  GANA {}  ·  {}",
                        side_tag(slot),
                        archetype.label()
                    )
                }
                RoundWinner::Draw => format!("{reason}  ·  EMPATE"),
            }
        }
        AnnouncementModel::MatchOver { slot, archetype } => {
            format!(
                "GANA {}  ·  {}  ·  F4 revancha",
                side_tag(slot),
                archetype.label()
            )
        }
    }
}

#[must_use]
pub const fn p2_mode_label(mode: P2ControlMode) -> &'static str {
    match mode {
        P2ControlMode::DummyStand => "Muñeco quieto",
        P2ControlMode::DummyAutoGuard => "Muñeco con guardia",
        P2ControlMode::Ai(AiLevel::Easy) => "IA fácil",
        P2ControlMode::Ai(AiLevel::Normal) => "IA normal",
        P2ControlMode::Ai(AiLevel::Hard) => "IA difícil",
        P2ControlMode::Manual2P => "Jugador 2",
    }
}

#[must_use]
pub fn notice(notice: NoticeKind) -> String {
    match notice {
        NoticeKind::P2Mode(mode) => format!("Rival: {}", p2_mode_label(mode)),
        NoticeKind::MatchRestarted => "Combate reiniciado".to_owned(),
        NoticeKind::LabVisibility(true) => "Laboratorio activado".to_owned(),
        NoticeKind::LabVisibility(false) => "Laboratorio oculto".to_owned(),
    }
}

#[must_use]
pub const fn control_action(action: ControlAction) -> &'static str {
    match action {
        ControlAction::Move => "Movimiento",
        ControlAction::Jump => "Saltar",
        ControlAction::Dash => "Impulso",
        ControlAction::Light => "Golpe ligero",
        ControlAction::Heavy => "Golpe pesado",
        ControlAction::GuardVanish => "Guardia / Esquive",
    }
}

#[must_use]
pub const fn control_techniques_header() -> &'static str {
    "Técnicas"
}

#[must_use]
pub const fn control_boost_action() -> &'static str {
    "Potenciar técnica"
}

#[must_use]
pub const fn direction_label(dir: RelDir) -> &'static str {
    match dir {
        RelDir::Toward => "adelante",
        RelDir::Away => "atrás",
        RelDir::Left => "izquierda",
        RelDir::Right => "derecha",
        RelDir::Neutral => "neutro",
    }
}

#[must_use]
pub const fn arrows_label() -> &'static str {
    "Flechas"
}

#[must_use]
pub const fn left_stick_label() -> &'static str {
    "Stick izq."
}

#[must_use]
pub fn energy_cost(cost: u16) -> String {
    format!("{cost} EN")
}

#[must_use]
pub const fn pause_title() -> &'static str {
    "PAUSA"
}

#[must_use]
pub const fn pause_menu_item(item: PauseMenuItem) -> &'static str {
    match item {
        PauseMenuItem::Continue => "Continuar",
        PauseMenuItem::RestartMatch => "Reiniciar pelea",
        PauseMenuItem::ChooseFighters => "Elegir personajes",
    }
}

#[must_use]
pub fn match_over_title(slot: FighterSlot, archetype: combat_core::FighterArchetype) -> String {
    format!("GANA {}  ·  {}", side_tag(slot), archetype.label())
}

#[must_use]
pub const fn match_over_menu_item(item: MatchOverMenuItem) -> &'static str {
    match item {
        MatchOverMenuItem::Rematch => "Revancha",
        MatchOverMenuItem::ChooseFighters => "Elegir personajes",
    }
}

#[must_use]
pub const fn match_over_menu_hint() -> &'static str {
    "W/S o Flechas: elegir  ·  J / Enter: aceptar"
}

#[must_use]
pub const fn select_title() -> &'static str {
    "SELECCIÓN DE PERSONAJES"
}

#[must_use]
pub const fn select_rival_header() -> &'static str {
    "RIVAL"
}

#[must_use]
pub const fn select_choosing_prompt(prompt: ChoosingPrompt) -> &'static str {
    match prompt {
        ChoosingPrompt::P1ChoosingOwn => "J1 elige luchador",
        ChoosingPrompt::P1ChoosingRival => "J1 elige rival",
        ChoosingPrompt::BothChoosing => "J1 y J2 eligen",
        ChoosingPrompt::WaitingForP1 => "Esperando a J1",
        ChoosingPrompt::WaitingForP2 => "Esperando a J2",
        ChoosingPrompt::Ready => "¡Listos!",
    }
}

#[must_use]
pub const fn select_side_status(status: SideStatus) -> &'static str {
    match status {
        SideStatus::Choosing {
            by_p1_for_rival: false,
        } => "Eligiendo",
        SideStatus::Choosing {
            by_p1_for_rival: true,
        } => "J1 elige rival",
        SideStatus::Confirmed => "Listo",
        SideStatus::Waiting => "Esperando a J1",
    }
}

#[must_use]
pub const fn power_tier_label(tier: PowerTier) -> &'static str {
    match tier {
        PowerTier::Low => "Bajo",
        PowerTier::Modest => "Moderado",
        PowerTier::Standard => "Estándar",
        PowerTier::High => "Alto",
        PowerTier::Apex => "Cima",
    }
}

#[must_use]
pub const fn stat_health_label() -> &'static str {
    "Salud"
}

#[must_use]
pub const fn stat_damage_label() -> &'static str {
    "Daño"
}

#[must_use]
pub const fn stat_speed_label() -> &'static str {
    "Velocidad"
}

#[must_use]
pub const fn stat_energy_label() -> &'static str {
    "Energía"
}

#[must_use]
pub fn stat_percent(value: u16) -> String {
    format!("{value}%")
}

#[must_use]
pub fn matchup_warning(
    outlook: MatchupOutlook,
    stronger_name: &str,
    weaker_name: &str,
) -> Option<String> {
    match outlook {
        MatchupOutlook::Even => None,
        MatchupOutlook::Favored => Some(format!("{stronger_name} tiene ventaja")),
        MatchupOutlook::Lopsided => Some(format!("{stronger_name} tiene mucha ventaja")),
        MatchupOutlook::Hopeless => Some(format!("{weaker_name} no puede ganar esta pelea")),
    }
}

#[must_use]
pub fn select_hint_p1_only(
    move_pair: &str,
    rival_pair: &str,
    confirm: &str,
    back: &str,
    pad: Option<&str>,
) -> String {
    let base = format!(
        "{move_pair}: luchador  ·  {rival_pair}: rival  ·  {confirm}: confirmar  ·  {back}: volver"
    );
    match pad {
        Some(pad_text) => format!("{base}  |  Mando: {pad_text}"),
        None => base,
    }
}

pub struct TwoPlayerSelectHint<'a> {
    pub p1_move: &'a str,
    pub rival_pair: &'a str,
    pub p1_confirm: &'a str,
    pub p1_back: &'a str,
    pub p2_move: &'a str,
    pub p2_confirm: &'a str,
    pub p2_back: &'a str,
    pub pad: Option<&'a str>,
}

#[must_use]
pub fn select_hint_two_players(hint: TwoPlayerSelectHint<'_>) -> String {
    let TwoPlayerSelectHint {
        p1_move,
        rival_pair,
        p1_confirm,
        p1_back,
        p2_move,
        p2_confirm,
        p2_back,
        pad,
    } = hint;
    match pad {
        Some(pad_text) => format!(
            "J1: {p1_move} · {rival_pair} rival · {p1_confirm} · {p1_back}  |  J2: {p2_move} · {p2_confirm} · {p2_back}  |  Mando: {pad_text}"
        ),
        None => format!(
            "J1: {p1_move} luchador · {rival_pair} rival · {p1_confirm} ok · {p1_back} volver  |  J2: {p2_move} luchador · {p2_confirm} ok · {p2_back} volver"
        ),
    }
}

#[must_use]
pub fn select_pad_hint(confirm: &str, back: &str) -> String {
    format!("Cruceta · {confirm} ok · {back} volver")
}

#[must_use]
pub const fn pause_menu_hint() -> &'static str {
    "W/S o Flechas: elegir  ·  J / Enter: aceptar  ·  Esc / F1: continuar"
}

#[must_use]
pub const fn pause_critical_flash_tip() -> &'static str {
    "Destello Crítico: pulsa ataque otra vez justo al impactar un golpe físico, o suelta Pesado en el destello."
}

#[must_use]
pub fn pause_vanish_tip() -> String {
    format!(
        "Esquive ({VANISH_ENERGY_COST} EN): pulsa Guardia justo antes del golpe, o mantén Guardia + Impulso al recibir o bloquear."
    )
}

#[must_use]
pub fn lab_tick(tick: u32) -> String {
    format!("Tick {tick}")
}

#[must_use]
pub const fn lab_state(paused: bool) -> &'static str {
    if paused { "PAUSA (. un tick)" } else { "60 Hz" }
}

#[must_use]
pub fn lab_rival(mode: P2ControlMode) -> String {
    format!("Rival: {}", p2_mode_label(mode))
}

#[must_use]
pub fn lab_distance(distance_centimeters: u32) -> String {
    format!(
        "Dist. {}.{:02} m",
        distance_centimeters / 100,
        distance_centimeters % 100
    )
}

#[must_use]
pub fn lab_advantage(advantage: Option<i32>) -> String {
    match advantage {
        Some(v) if v > 0 => format!("+{v} a favor de {}", side_tag(FighterSlot::P1)),
        Some(v) if v < 0 => format!("{v} a favor de {}", side_tag(FighterSlot::P2)),
        Some(_) => "0 (parejo)".to_owned(),
        None => "--".to_owned(),
    }
}

#[must_use]
pub fn lab_advantage_field(advantage: Option<i32>) -> String {
    format!("Ventaja: {}", lab_advantage(advantage))
}

#[must_use]
pub fn lab_hp(hp: u16, max_hp: u16) -> String {
    format!("HP {hp}/{max_hp}")
}

#[must_use]
pub fn lab_energy(energy: u16, max_energy: u16) -> String {
    format!("EN {energy}/{max_energy}")
}

#[must_use]
pub fn lab_vanish_cd(ticks: u16) -> String {
    format!("Esq: {ticks}f")
}

#[must_use]
pub const fn lab_event_prefix() -> &'static str {
    "Evento:"
}

#[must_use]
pub const fn lab_keys_hint() -> &'static str {
    "F1 pausa  ·  . un tick  ·  F2 rival  ·  F3 personajes  ·  F4 reiniciar  ·  F5 ocultar"
}

#[must_use]
pub const fn lab_legend_label(kind: FrameStateKind) -> &'static str {
    match kind {
        FrameStateKind::Neutral => "Neutro",
        FrameStateKind::Movement => "Mov.",
        FrameStateKind::Charge => "Carga",
        FrameStateKind::Startup => "Inicio",
        FrameStateKind::Active => "Activo",
        FrameStateKind::CancelWindow => "Cancel",
        FrameStateKind::Recovery => "Recup.",
        FrameStateKind::Guard => "Guardia",
        FrameStateKind::Blockstun => "Bloqueo",
        FrameStateKind::Hitstun => "Golpe",
        FrameStateKind::Invulnerable => "Invuln.",
        FrameStateKind::Hitstop => "Impacto",
    }
}

#[must_use]
pub const fn cast_power_label(power: CastPower) -> &'static str {
    match power {
        CastPower::Base => "Base",
        CastPower::Boosted => "Potenciada",
        CastPower::Full => "MÁXIMA",
    }
}

#[must_use]
pub fn lab_action(slot: FighterSlot, fighter: &FighterState, is_human: bool) -> String {
    match fighter.action {
        ActionState::Locomotion(LocomotionState::GroundedFree) => "Neutro".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Left,
            ..
        }) => "Paso izq.".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Right,
            ..
        }) => "Paso der.".to_owned(),
        ActionState::Locomotion(LocomotionState::Sidestep {
            dir: StepDirection::Back,
            ..
        }) => "Paso atrás".to_owned(),
        ActionState::Locomotion(LocomotionState::HomingDash { .. }) => "Impulso".to_owned(),
        ActionState::Locomotion(LocomotionState::DashRecovery { .. }) => {
            "Recup. impulso".to_owned()
        }
        ActionState::Locomotion(LocomotionState::Airborne { .. }) => "En el aire".to_owned(),
        ActionState::Casting {
            move_id,
            tick,
            progress,
        } => {
            let prompt = if is_human {
                fighter
                    .expected_boost()
                    .map(|key| format!(" [{}]", boost_key_label(slot, key)))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            format!(
                "Conjuro {} {tick}f ({}){prompt}",
                move_id.label(),
                cast_power_label(progress.power)
            )
        }
        ActionState::ChargingHeavy {
            move_id,
            charge_ticks,
        } => format!("Carga {} ({charge_ticks}f)", move_id.label()),
        ActionState::Attacking {
            move_id,
            tick,
            critical_flash: true,
            ..
        } => format!("DESTELLO {} f{tick}", move_id.label()),
        ActionState::Attacking { move_id, tick, .. } => format!("{} f{tick}", move_id.label()),
        ActionState::Guarding { blockstun_ticks: 0 } => "Guardia".to_owned(),
        ActionState::Guarding { blockstun_ticks } => format!("Bloqueo ({blockstun_ticks}f)"),
        ActionState::Vanish { ticks_left } => format!("Esquive ({ticks_left}f)"),
        ActionState::Hitstun { ticks_left, .. } => format!("Aturdido ({ticks_left}f)"),
        ActionState::Knockdown { ticks_left } => format!("Derribado ({ticks_left}f)"),
        ActionState::KnockedOut => "KO".to_owned(),
    }
}

#[must_use]
pub fn lab_effects(fighter: &FighterState) -> String {
    let mut parts = Vec::new();
    let hz = u32::from(SIMULATION_HZ);
    for active in fighter.effects().iter() {
        let tenths = ((u32::from(active.ticks_left) * 10 + hz / 2) / hz).max(1);
        parts.push(format!(
            "{} {}.{} s",
            effect_name(active.id),
            tenths / 10,
            tenths % 10
        ));
    }
    parts.join(" · ")
}

#[must_use]
pub fn lab_event(event: LabEvent) -> String {
    match event {
        LabEvent::Ready => "Listo".to_owned(),
        LabEvent::P2ModeChanged(mode) => format!("Rival: {}", p2_mode_label(mode)),
        LabEvent::MatchupChanged(p1, p2) => format!("{} contra {}", p1.label(), p2.label()),
        LabEvent::MatchRestarted => "Combate reiniciado".to_owned(),
        LabEvent::Combat(combat) => lab_combat_event(combat),
    }
}

fn lab_combat_event(event: CombatEvent) -> String {
    match event {
        CombatEvent::MoveStarted {
            attacker,
            move_id,
            charged,
        } => {
            if charged {
                format!("{} {} (cargado)", side_tag(attacker), move_id.label())
            } else {
                format!("{} {}", side_tag(attacker), move_id.label())
            }
        }
        CombatEvent::TechniqueUsed {
            attacker,
            move_id,
            energy_spent,
        } => format!(
            "{} técnica {} (-{energy_spent} EN)",
            side_tag(attacker),
            move_id.label()
        ),
        CombatEvent::InsufficientEnergy {
            fighter,
            required,
            current,
        } => format!("{} sin energía ({current}/{required})", side_tag(fighter)),
        CombatEvent::CastBoosted { caster, power } => {
            format!("{} conjuro {}", side_tag(caster), cast_power_label(power))
        }
        CombatEvent::BoostMissed { caster } => {
            format!("{} falló el potenciado", side_tag(caster))
        }
        CombatEvent::HitLanded {
            attacker,
            move_id,
            damage,
            guard_broken,
            ..
        } => {
            if guard_broken {
                format!(
                    "{} {} · GUARDIA ROTA (-{damage} HP)",
                    side_tag(attacker),
                    move_id.label()
                )
            } else {
                format!(
                    "{} {} impacta (-{damage} HP)",
                    side_tag(attacker),
                    move_id.label()
                )
            }
        }
        CombatEvent::CriticalFlash {
            attacker, damage, ..
        } => format!(
            "{} DESTELLO CRÍTICO (-{damage} HP · ZONA)",
            side_tag(attacker)
        ),
        CombatEvent::DelayedDetonation {
            attacker,
            damage,
            blocked,
            ..
        } => {
            if blocked {
                format!("{} eco bloqueado (-{damage} HP)", side_tag(attacker))
            } else {
                format!("{} detonación de eco (-{damage} HP)", side_tag(attacker))
            }
        }
        CombatEvent::WallSlam { victim, damage } => {
            format!(
                "Choque contra el muro sobre {} (-{damage} HP)",
                side_tag(victim)
            )
        }
        CombatEvent::AttackBlocked {
            attacker, move_id, ..
        } => format!("{} {} bloqueado", side_tag(attacker), move_id.label()),
        CombatEvent::Vanished { defender, behind } => {
            format!(
                "{} esquiva detrás de {}",
                side_tag(defender),
                side_tag(behind)
            )
        }
        CombatEvent::Clashed => "¡Choque de ataques!".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{FighterArchetype, RoundEnd};

    use super::*;
    use crate::ui::model::RoundWinner;

    #[test]
    fn effect_formats_name_and_tenths_in_spanish() {
        assert_eq!(
            effect(EffectModel {
                id: EffectId::Zone,
                tenths_left: 42,
            }),
            "ZONA 4.2 s"
        );
        assert_eq!(
            effect(EffectModel {
                id: EffectId::Zone,
                tenths_left: 100,
            }),
            "ZONA 10.0 s"
        );
    }

    #[test]
    fn combo_formats_hit_count_in_spanish() {
        assert_eq!(combo_hits(2), "2 GOLPES");
        assert_eq!(combo_hits(5), "5 GOLPES");
    }

    #[test]
    fn every_callout_matches_expected_spanish_copy() {
        let cases = [
            (CalloutKind::CriticalFlash, "DESTELLO CRÍTICO"),
            (CalloutKind::GuardBroken, "GUARDIA ROTA"),
            (CalloutKind::InsufficientEnergy, "SIN ENERGÍA"),
            (CalloutKind::TechniqueBoosted, "TÉCNICA POTENCIADA"),
            (CalloutKind::FullPower, "POTENCIA MÁXIMA"),
            (CalloutKind::BoostMissed, "FALLASTE EL POTENCIADO"),
            (CalloutKind::Vanish, "ESQUIVE"),
            (CalloutKind::WallSlam, "CHOQUE CONTRA EL MURO"),
        ];
        for (kind, expected) in cases {
            assert_eq!(callout(kind), expected);
        }
    }

    #[test]
    fn announcement_formats_every_phase_and_pause() {
        let brawler = FighterArchetype::VesselBrawler;
        let tactician = FighterArchetype::ArcaneZoner;
        let cases = [
            (AnnouncementModel::Paused, "PAUSA"),
            (AnnouncementModel::RoundIntro(1), "RONDA 1"),
            (AnnouncementModel::RoundIntro(3), "RONDA 3"),
            (AnnouncementModel::Fight, "¡PELEEN!"),
            (
                AnnouncementModel::RoundOver {
                    end: RoundEnd::KnockOut,
                    winner: RoundWinner::Fighter {
                        slot: FighterSlot::P1,
                        archetype: brawler,
                    },
                },
                "KO  ·  GANA J1  ·  Vessel Brawler",
            ),
            (
                AnnouncementModel::RoundOver {
                    end: RoundEnd::TimeUp,
                    winner: RoundWinner::Fighter {
                        slot: FighterSlot::P2,
                        archetype: tactician,
                    },
                },
                "TIEMPO  ·  GANA J2  ·  Arcane Tactician",
            ),
            (
                AnnouncementModel::RoundOver {
                    end: RoundEnd::KnockOut,
                    winner: RoundWinner::Draw,
                },
                "KO  ·  EMPATE",
            ),
            (
                AnnouncementModel::RoundOver {
                    end: RoundEnd::TimeUp,
                    winner: RoundWinner::Draw,
                },
                "TIEMPO  ·  EMPATE",
            ),
            (
                AnnouncementModel::MatchOver {
                    slot: FighterSlot::P1,
                    archetype: brawler,
                },
                "GANA J1  ·  Vessel Brawler  ·  F4 revancha",
            ),
        ];
        for (ann, expected) in cases {
            assert_eq!(announcement(ann), expected);
        }
    }

    #[test]
    fn mirror_match_tags_sides_in_panels_and_announcements_but_not_notices() {
        let brawler = FighterArchetype::VesselBrawler;
        assert_eq!(
            fighter_panel_name(FighterSlot::P1, brawler.label()),
            "J1 · Vessel Brawler"
        );
        assert_eq!(
            fighter_panel_name(FighterSlot::P2, brawler.label()),
            "J2 · Vessel Brawler"
        );
        assert_eq!(
            announcement(AnnouncementModel::RoundOver {
                end: RoundEnd::KnockOut,
                winner: RoundWinner::Fighter {
                    slot: FighterSlot::P1,
                    archetype: brawler,
                },
            }),
            "KO  ·  GANA J1  ·  Vessel Brawler"
        );
        assert_eq!(
            announcement(AnnouncementModel::RoundOver {
                end: RoundEnd::KnockOut,
                winner: RoundWinner::Fighter {
                    slot: FighterSlot::P2,
                    archetype: brawler,
                },
            }),
            "KO  ·  GANA J2  ·  Vessel Brawler"
        );
        assert_eq!(
            announcement(AnnouncementModel::MatchOver {
                slot: FighterSlot::P2,
                archetype: brawler,
            }),
            "GANA J2  ·  Vessel Brawler  ·  F4 revancha"
        );
        assert_eq!(
            lab_event(LabEvent::MatchupChanged(brawler, brawler)),
            "Vessel Brawler contra Vessel Brawler"
        );
    }

    #[test]
    fn notices_use_spanish_and_real_fighter_labels() {
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::Ai(AiLevel::Hard))),
            "Rival: IA difícil"
        );
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::DummyStand)),
            "Rival: Muñeco quieto"
        );
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::DummyAutoGuard)),
            "Rival: Muñeco con guardia"
        );
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::Ai(AiLevel::Easy))),
            "Rival: IA fácil"
        );
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::Ai(AiLevel::Normal))),
            "Rival: IA normal"
        );
        assert_eq!(
            notice(NoticeKind::P2Mode(P2ControlMode::Manual2P)),
            "Rival: Jugador 2"
        );
        assert_eq!(notice(NoticeKind::MatchRestarted), "Combate reiniciado");
        assert_eq!(
            notice(NoticeKind::LabVisibility(true)),
            "Laboratorio activado"
        );
        assert_eq!(
            notice(NoticeKind::LabVisibility(false)),
            "Laboratorio oculto"
        );
    }
}
