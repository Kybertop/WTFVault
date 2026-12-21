use crate::armory::types::{LocalTitleEntry, RareTitle};

struct KnownRareTitle {
    pattern: &'static str,
    rarity_percent: f32,
    tier: &'static str,
    category: &'static str,
}

/// Curated database of prestigious / rare Retail WoW titles with playerbase rarity % estimates.
/// Matched against Companion Addon knownTitles (and active Armory title) via case-insensitive substring.
const RARE_TITLE_CATALOG: &[KnownRareTitle] = &[
    // Ultra-Rare / Unobtainable Legacy (0.01% - 0.15%)
    KnownRareTitle { pattern: "scarab lord", rarity_percent: 0.01, tier: "Mythic", category: "Legacy" },
    KnownRareTitle { pattern: "death's demise", rarity_percent: 0.04, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "celestial defender", rarity_percent: 0.05, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "grand crusader", rarity_percent: 0.05, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "the magic seeker", rarity_percent: 0.03, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "conqueror of naxxramas", rarity_percent: 0.03, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "obsidian slayer", rarity_percent: 0.04, tier: "Mythic", category: "Realm First" },
    KnownRareTitle { pattern: "the immortal", rarity_percent: 0.18, tier: "Legendary", category: "Legacy Raid" },
    KnownRareTitle { pattern: "the undying", rarity_percent: 0.35, tier: "Legendary", category: "Legacy Raid" },
    KnownRareTitle { pattern: "champion of ulduar", rarity_percent: 0.25, tier: "Legendary", category: "Legacy Raid" },
    KnownRareTitle { pattern: "conqueror of ulduar", rarity_percent: 0.20, tier: "Legendary", category: "Legacy Raid" },
    KnownRareTitle { pattern: "hand of a'dal", rarity_percent: 0.60, tier: "Legendary", category: "Legacy" },
    KnownRareTitle { pattern: "champion of the naaru", rarity_percent: 0.70, tier: "Legendary", category: "Legacy" },
    KnownRareTitle { pattern: "the argent defender", rarity_percent: 0.12, tier: "Mythic", category: "Legacy Raid" },
    KnownRareTitle { pattern: "herald of the titans", rarity_percent: 0.90, tier: "Epic", category: "Feat of Strength" },
    KnownRareTitle { pattern: "mistwalker", rarity_percent: 0.08, tier: "Mythic", category: "Challenge Mode" },
    KnownRareTitle { pattern: "the undaunted", rarity_percent: 1.40, tier: "Epic", category: "Challenge Mode" },
    KnownRareTitle { pattern: "warlord of draenor", rarity_percent: 0.85, tier: "Epic", category: "PvP" },
    KnownRareTitle { pattern: "lord of war", rarity_percent: 0.55, tier: "Legendary", category: "PvP" },
    KnownRareTitle { pattern: "lady of war", rarity_percent: 0.55, tier: "Legendary", category: "PvP" },
    // Rank 1 / Gladiator PvP Titles
    KnownRareTitle { pattern: "gladiator", rarity_percent: 0.25, tier: "Mythic", category: "PvP Rank 1 / Glad" },
    KnownRareTitle { pattern: "soloist", rarity_percent: 0.15, tier: "Mythic", category: "PvP Rank 1" },
    KnownRareTitle { pattern: "legend", rarity_percent: 0.35, tier: "Legendary", category: "PvP Solo Shuffle" },
    KnownRareTitle { pattern: "hero of the horde", rarity_percent: 0.12, tier: "Mythic", category: "PvP RBG" },
    KnownRareTitle { pattern: "hero of the alliance", rarity_percent: 0.12, tier: "Mythic", category: "PvP RBG" },
    KnownRareTitle { pattern: "high warlord", rarity_percent: 0.45, tier: "Legendary", category: "PvP RBG" },
    KnownRareTitle { pattern: "grand marshal", rarity_percent: 0.45, tier: "Legendary", category: "PvP RBG" },
    KnownRareTitle { pattern: "the bloodthirsty", rarity_percent: 0.38, tier: "Legendary", category: "PvP" },
    KnownRareTitle { pattern: "battlemaster", rarity_percent: 0.65, tier: "Legendary", category: "PvP" },
    KnownRareTitle { pattern: "khan", rarity_percent: 0.50, tier: "Legendary", category: "PvP" },
    KnownRareTitle { pattern: "arena master", rarity_percent: 0.30, tier: "Legendary", category: "PvP Legacy" },
    KnownRareTitle { pattern: "duelist", rarity_percent: 1.80, tier: "Epic", category: "PvP" },
    // Hall of Fame (Top 100/200 Guilds Worldwide)
    KnownRareTitle { pattern: "famed slayer", rarity_percent: 0.18, tier: "Mythic", category: "Hall of Fame" },
    KnownRareTitle { pattern: "famed bane", rarity_percent: 0.18, tier: "Mythic", category: "Hall of Fame" },
    KnownRareTitle { pattern: "famed defender", rarity_percent: 0.18, tier: "Mythic", category: "Hall of Fame" },
    KnownRareTitle { pattern: "famed vanquisher", rarity_percent: 0.18, tier: "Mythic", category: "Hall of Fame" },
    // Mythic+ 0.1% Title Heroes
    KnownRareTitle { pattern: "the tempered hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the enterprising hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the unbound hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the draconic hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the dreaming hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the smoldering hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the thundering hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the shrouded hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the cryptic hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    KnownRareTitle { pattern: "the tormented hero", rarity_percent: 0.10, tier: "Mythic", category: "Mythic+ 0.1%" },
    // Cutting Edge / Mythic End-Boss Raid Titles
    KnownRareTitle { pattern: "voidvanquisher", rarity_percent: 0.65, tier: "Legendary", category: "Mythic Raid" },
    KnownRareTitle { pattern: "queenslayer", rarity_percent: 0.90, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the chrome king", rarity_percent: 0.85, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "blazing", rarity_percent: 1.10, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "heir to the void", rarity_percent: 1.15, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the incarnate", rarity_percent: 1.25, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "guardian of the pattern", rarity_percent: 1.30, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "breaker of chains", rarity_percent: 1.35, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "sinbreaker", rarity_percent: 1.50, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the uncorrupted", rarity_percent: 1.70, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the eternal", rarity_percent: 1.80, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "hero of dazar'alor", rarity_percent: 1.90, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the purifier", rarity_percent: 2.10, tier: "Epic", category: "Mythic Raid" },
    KnownRareTitle { pattern: "titanslayer", rarity_percent: 2.40, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the darkener", rarity_percent: 2.20, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "vengeance incarnate", rarity_percent: 2.50, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "the dream", rarity_percent: 2.80, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "defiler's end", rarity_percent: 2.60, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "ironbane", rarity_percent: 2.70, tier: "Rare", category: "Mythic Raid" },
    KnownRareTitle { pattern: "hellscream's downfall", rarity_percent: 3.10, tier: "Rare", category: "Mythic Raid" },
    // Prestige Grind / Exploration / Collection Titles
    KnownRareTitle { pattern: "the insane", rarity_percent: 1.65, tier: "Epic", category: "Prestige" },
    KnownRareTitle { pattern: "salty", rarity_percent: 2.30, tier: "Rare", category: "Professions" },
    KnownRareTitle { pattern: "the seeker of knowledge", rarity_percent: 1.85, tier: "Epic", category: "Archaeology" },
    KnownRareTitle { pattern: "professor", rarity_percent: 2.40, tier: "Rare", category: "Archaeology" },
    KnownRareTitle { pattern: "the camel-hoarder", rarity_percent: 2.10, tier: "Epic", category: "Rare Spawn" },
    KnownRareTitle { pattern: "predator", rarity_percent: 2.60, tier: "Rare", category: "Exploration" },
    KnownRareTitle { pattern: "the bloodsail admiral", rarity_percent: 3.20, tier: "Rare", category: "Reputation" },
    KnownRareTitle { pattern: "the loremaster", rarity_percent: 3.50, tier: "Rare", category: "Quests" },
    KnownRareTitle { pattern: "the exalted", rarity_percent: 4.20, tier: "Rare", category: "Reputation" },
    KnownRareTitle { pattern: "esteemed", rarity_percent: 1.40, tier: "Epic", category: "Reputation" },
    KnownRareTitle { pattern: "the faceless one", rarity_percent: 1.55, tier: "Epic", category: "Solo Challenge" },
    KnownRareTitle { pattern: "tower ranger", rarity_percent: 0.75, tier: "Legendary", category: "Solo Challenge" },
    KnownRareTitle { pattern: "veilstrider", rarity_percent: 1.20, tier: "Epic", category: "Meta Achievement" },
    KnownRareTitle { pattern: "isles influencer", rarity_percent: 1.60, tier: "Epic", category: "Meta Achievement" },
    KnownRareTitle { pattern: "khaz algar", rarity_percent: 1.90, tier: "Epic", category: "Meta Achievement" },
    KnownRareTitle { pattern: "the chosen", rarity_percent: 0.60, tier: "Legendary", category: "Legacy Raid" },
    KnownRareTitle { pattern: "the proven assailant", rarity_percent: 1.10, tier: "Epic", category: "Proving Grounds" },
    KnownRareTitle { pattern: "the proven defender", rarity_percent: 0.95, tier: "Epic", category: "Proving Grounds" },
    KnownRareTitle { pattern: "the proven healer", rarity_percent: 0.90, tier: "Epic", category: "Proving Grounds" },
];

pub fn match_rarest_titles(
    known_titles: &[LocalTitleEntry],
    active_title: Option<&str>,
    limit: usize,
) -> Vec<RareTitle> {
    let mut matched: Vec<RareTitle> = Vec::new();
    let mut seen_lower = std::collections::HashSet::new();

    let mut check_title = |id: u32, raw_name: &str| {
        let cleaned = raw_name.trim();
        if cleaned.is_empty() {
            return;
        }
        let lower = cleaned.to_ascii_lowercase();
        if !seen_lower.insert(lower.clone()) {
            return;
        }
        for entry in RARE_TITLE_CATALOG {
            if lower.contains(entry.pattern) {
                matched.push(RareTitle {
                    title_id: id,
                    name: cleaned.to_string(),
                    rarity_percent: entry.rarity_percent,
                    tier: entry.tier.to_string(),
                    category: entry.category.to_string(),
                });
                return;
            }
        }
    };

    for t in known_titles {
        check_title(t.id, &t.name);
    }
    if let Some(active) = active_title {
        check_title(0, active);
    }

    matched.sort_by(|a, b| {
        a.rarity_percent
            .partial_cmp(&b.rarity_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    matched.truncate(limit);
    matched
}
