use crate::fighters::PowerTier;
use crate::input::FighterSlot;

/// How lopsided a fight is expected to be, from the power tiers alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchupOutlook {
    Even,
    Favored,
    Lopsided,
    Hopeless,
}

impl MatchupOutlook {
    /// Lowest and highest win rate the stronger side should have, in percent.
    #[must_use]
    pub const fn expected_win_percent(self) -> (u8, u8) {
        match self {
            Self::Even => (45, 55),
            Self::Favored => (65, 80),
            Self::Lopsided => (85, 95),
            Self::Hopeless => (99, 100),
        }
    }
}

/// What the selection screen warns about before a fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Matchup {
    pub outlook: MatchupOutlook,
    /// `None` when both sides have the same tier.
    pub stronger: Option<FighterSlot>,
}

#[must_use]
pub const fn matchup(p1: PowerTier, p2: PowerTier) -> Matchup {
    let (p1, p2) = (p1 as u8, p2 as u8);
    let outlook = match p1.abs_diff(p2) {
        0 => MatchupOutlook::Even,
        1 => MatchupOutlook::Favored,
        2 => MatchupOutlook::Lopsided,
        _ => MatchupOutlook::Hopeless,
    };
    let stronger = if p1 > p2 {
        Some(FighterSlot::P1)
    } else if p2 > p1 {
        Some(FighterSlot::P2)
    } else {
        None
    };
    Matchup { outlook, stronger }
}
