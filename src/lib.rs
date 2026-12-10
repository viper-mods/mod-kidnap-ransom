//! Kidnap & Ransom (`viper_kidnap_ransom`) for GTA VI (VIper).
//!
//! Grab NPCs at gunpoint and shove them into a car, pull off backseat carjacking ambushes,
//! hold captives at your safehouse for a growing ransom while police heat builds,
//! and run dynamic ransom handoffs with jewelry/drug bag bonuses and bodyguard
//! or cartel ambushes.
//!
//! ## Default Hotkeys (rebindable in VIper Launcher -> Key Bindings or `mods/viper_kidnap_ransom.toml`)
//! - **Mod Menu (`menu`)**: auto-assigned a free `F5`–`F12` key via `m.mod_menu(...)`
//! - **`kidnap_npc`**: `5` (auto-seeded into `mods/viper_kidnap_ransom.toml` `[keys]`)
//! - **`backseat_ambush`**: `6` (auto-seeded into `mods/viper_kidnap_ransom.toml` `[keys]`)

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::query::Hits;
use viper::{
    Blip, BlipType, DrivingStyle, Flow, Gait, Game, Model, Ped, RelationshipGroup, Result,
    ScriptHandle, Seat, TaskId, Vec3, Weapon,
};
#[cfg(not(test))]
use viper::{Chord, Key, Mod};
use viper_rt::command::Args;
use viper_rt::config::Config;
use viper_rt::engine;
#[cfg(not(test))]
use viper_rt::sys;

mod hotkeys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.2.0";

// Default `[keys]` seeded into `mods/viper_kidnap_ransom.toml`.
// Default hotkeys: plain digit-row keys (see `hotkeys`). Were Alt+T / Alt+B before 0.1.1.
const DEFAULT_KEY_KIDNAP_NPC: &str = "5";
const DEFAULT_KEY_BACKSEAT_AMBUSH: &str = "6";

// Store keys (`g.store()`).
const KEY_CROWD_WITNESS_HEAT: &str = "kidnap_ransom.crowd_witness_heat";
const KEY_AMBUSH_RISK: &str = "kidnap_ransom.ambush_risk";

// Menu layout constants.
const PAGE_MAIN: u32 = 0;

const ROW_STATUS: usize = 0;
const ROW_KIDNAP: usize = 1;
const ROW_BACKSEAT: usize = 2;
const ROW_DEMAND_RANSOM: usize = 3;
const ROW_HOLD_SAFEHOUSE: usize = 4;
const ROW_ACCEPT_OR_RELEASE: usize = 5;
const ROW_CROWD_HEAT: usize = 6;
const ROW_AMBUSH_RISK: usize = 7;

// Gameplay radii & timing constants.
/// How close a target must be to grab them.
const GRAB_RANGE_M: f32 = 2.5;
/// How far in front of the player a grabbed captive is held.
const GRAB_HOLD_OFFSET_M: f32 = 0.7;
const GRAB_SNAP_DIST_M: f32 = 2.8;
const GRAB_LERP: f32 = 0.55;
/// The grab hold runs every frame (about); the captive's own tasks are cleared this often.
const GRAB_TICK_MS: u64 = 16;
const GRAB_TASK_REFRESH_MS: u64 = 600;
/// How close a car must be to shove the grabbed captive in.
const SHOVE_CAR_RANGE_M: f32 = 6.0;
/// How close the captive must be to hold them at a safehouse.
const SAFEHOUSE_REACH_M: f32 = 8.0;
/// A seated captive out of the car this close to the player on foot came out with them.
const FOLLOW_OUT_RANGE_M: f32 = 8.0;
/// A captive on the run is lost this far away, or after this long.
const ESCAPE_LOST_DIST_M: f32 = 120.0;
const ESCAPE_LOST_MS: u64 = 90_000;
const VEHICLE_SEARCH_RANGE_M: f32 = 16.0;
const WITNESS_RADIUS_M: f32 = 25.0;
const CROWD_WANTED_THRESHOLD: usize = 3;
const BACKSEAT_CAR_RANGE_M: f32 = 8.0;
const BACKSEAT_DRIVER_LURE_RANGE_M: f32 = 35.0;
const BACKSEAT_LURE_DELAY_MS: u64 = 4_000;
/// A lured owner who hasn't got in after this long takes the wheel at once.
const BACKSEAT_LURE_TIMEOUT_MS: u64 = 20_000;
/// Long drives go in legs this long; the next one is ordered this close to the end of one.
const DRIVE_LEG_M: f32 = 150.0;
const DRIVE_LEG_REORDER_M: f32 = 60.0;
/// A held driver standing still this long gets the order again.
const DRIVE_STALL_MS: u64 = 12_000;
const BACKSEAT_ARRIVAL_RADIUS_M: f32 = 18.0;
const BACKSEAT_DRIVE_SPEED_MPS: f32 = 22.0;

const HANDOFF_MIN_DIST_M: f32 = 250.0;
const HANDOFF_MAX_DIST_M: f32 = 500.0;
const HANDOFF_WAYPOINT_MIN_DIST_M: f32 = 60.0;
const HANDOFF_SPAWN_RADIUS_M: f32 = 75.0;
const HANDOFF_TRIGGER_RADIUS_M: f32 = 18.0;
const HANDOFF_CAPTIVE_PRESENT_RADIUS_M: f32 = 30.0;
const HANDOFF_PEACEFUL_CLEANUP_MS: u64 = 15_000;
const GUARD_AMMO: u32 = 240;

const TICK_INTERVAL_MS: u64 = 500;
const MENU_REFRESH_MS: u64 = 400;
const MS_PER_MINUTE: u64 = 60_000;

// Verified GTA VI 1.0.2.1 protagonist model hashes (`player_story000_01` = Jason, `player_story000_00` = Lucia).
const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

// Verified GTA VI 1.0.2.1 script native hashes.
const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;
const NATIVE_IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;

const REL_HATE: u32 = 5;

const HATES_PLAYER_GROUP: RelationshipGroup = RelationshipGroup::from_name("HATES_PLAYER");

/// Verified GTA VI 1.0.2.1 law enforcement & security human ped model hashes
/// (these NPCs resist kidnapping and fight back).
const LEO_SECURITY_MODEL_HASHES: &[u64] = &[
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
    0x1790_F600_F07B_321B, // s_f_m_dirtycops_00
    0xDFD6_736E_AE43_BE37, // cs_dirtycop_01
    0x1BEA_588A_CACF_75AD, // cs_dirtycop_02
    0xCE2C_08B1_3D84_309F, // cs_parole_officer
    0xE309_3586_4A8F_DB5A, // s_m_x_aa_armoredswat_00
    0x7836_2824_84C6_4B0B, // s_m_x_aa_coastguardtacticallight_00
    0xEE73_56B2_4682_FB94, // s_m_x_aa_elitecoastguard_00
    0x7C16_0984_8CA4_9D85, // s_m_x_aa_coastguard_00
    0x12CD_96FF_8452_592A, // s_f_x_aa_coastguard_00
    0x3FDC_A8BF_D9F8_00AE, // s_m_x_aa_navycombat_00
    0xA562_4D7F_943B_F2D0, // s_m_x_aa_parkranger_00
    0x9B6F_2398_3ACB_EF8A, // s_f_x_aa_parkranger_00
    0x578E_3969_C3F1_BC3A, // s_m_x_aa_securityguardprison_00
    0x397A_DC12_AC14_EEE3, // s_f_m_prison_guard_00
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
];

/// Verified GTA VI 1.0.2.1 human fallback models for spawned contacts/guards/drivers
/// when no ambient human ped models are loaded nearby.
const VERIFIED_HUMAN_FALLBACK_MODELS: &[u64] = &[
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
];

// -------------------------------------------------------------------------------------------------
// Pure-Rust Domain Types, Rules & Math (Host Unit-Tested)
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmbushRisk {
    Normal,
    High,
    Off,
}

impl AmbushRisk {
    fn from_u64(v: u64) -> Self {
        match v {
            1 => Self::High,
            2 => Self::Off,
            _ => Self::Normal,
        }
    }

    fn to_u64(self) -> u64 {
        match self {
            Self::Normal => 0,
            Self::High => 1,
            Self::Off => 2,
        }
    }

    fn cycle(self) -> Self {
        match self {
            Self::Normal => Self::High,
            Self::High => Self::Off,
            Self::Off => Self::Normal,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KidnapConfig {
    crowd_witness_heat: bool,
    ambush_risk: AmbushRisk,
}

impl Default for KidnapConfig {
    fn default() -> Self {
        Self {
            crowd_witness_heat: true,
            ambush_risk: AmbushRisk::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NpcArchetype {
    WealthyVip,
    CartelTrafficker,
    Civilian,
}

impl NpcArchetype {
    fn label(self) -> &'static str {
        match self {
            Self::WealthyVip => "Wealthy VIP",
            Self::CartelTrafficker => "Cartel Trafficker",
            Self::Civilian => "Civilian",
        }
    }

    fn bonus_loot_kind(self) -> BonusLootKind {
        match self {
            Self::WealthyVip => BonusLootKind::JewelryBag,
            Self::CartelTrafficker => BonusLootKind::DrugBag,
            Self::Civilian => BonusLootKind::PersonalValuables,
        }
    }

    /// Ransom growth per minute while held at a safehouse ($500–$1,500/min).
    fn safehouse_growth_per_min(self) -> u32 {
        match self {
            Self::WealthyVip => 1_500,
            Self::CartelTrafficker => 1_000,
            Self::Civilian => 500,
        }
    }

    /// Police heat percentage gained per minute while holding captive at a safehouse.
    fn safehouse_heat_per_min(self) -> u32 {
        match self {
            Self::WealthyVip => 25,
            Self::CartelTrafficker => 20,
            Self::Civilian => 15,
        }
    }

    /// Number of additional armed guards/bodyguards accompanying the handoff contact.
    fn handoff_guard_count(self) -> usize {
        match self {
            Self::WealthyVip => 3,
            Self::CartelTrafficker => 3,
            Self::Civilian => 1,
        }
    }

    /// Ambush percentage (0..=100) when bringing the captive alive to the handoff.
    fn ambush_chance_pct(self, risk: AmbushRisk) -> u8 {
        match risk {
            AmbushRisk::Off => 0,
            AmbushRisk::Normal => match self {
                Self::WealthyVip => 35,
                Self::CartelTrafficker => 45,
                Self::Civilian => 10,
            },
            AmbushRisk::High => match self {
                Self::WealthyVip => 60,
                Self::CartelTrafficker => 70,
                Self::Civilian => 25,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BonusLootKind {
    JewelryBag,
    DrugBag,
    PersonalValuables,
}

impl BonusLootKind {
    fn label(self) -> &'static str {
        match self {
            Self::JewelryBag => "Jewelry Bag",
            Self::DrugBag => "Drug Bag",
            Self::PersonalValuables => "Watch & Pocket Cash",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaptiveProfile {
    archetype: NpcArchetype,
    base_ransom: u32,
    bonus_kind: BonusLootKind,
    bonus_value: u32,
    beg_offer: u32,
}

/// Deterministic 64-bit hash mixer (splitmix64 finalizer).
fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn is_leo_or_security_model(model_hash: u64) -> bool {
    LEO_SECURITY_MODEL_HASHES.contains(&model_hash)
}

/// Deterministically classifies an NPC into Wealthy VIP, Cartel/Drug Trafficker, or Civilian
/// based on ped model hash and context (in/near vehicle, interior).
fn classify_npc(model_hash: u64, near_vehicle: bool, in_interior: bool) -> CaptiveProfile {
    let h1 = mix64(model_hash ^ 0x517C_C1B7_2722_0A95);
    let h2 = mix64(model_hash.wrapping_add(0x9E37_79B9_7F4A_7C15));

    // Bucket 0..100 with slight context bias:
    // - In an interior: slightly higher chance of Wealthy VIP / Cartel
    // - Near a vehicle: balanced mix
    let mut bucket = (h1 % 100) as u32;
    if in_interior && bucket >= 45 && bucket < 55 {
        bucket = 20; // nudge toward Wealthy VIP
    } else if near_vehicle && bucket >= 55 && bucket < 63 {
        bucket = 40; // nudge toward Cartel Trafficker
    }

    let archetype = if bucket < 28 {
        NpcArchetype::WealthyVip
    } else if bucket < 55 {
        NpcArchetype::CartelTrafficker
    } else {
        NpcArchetype::Civilian
    };

    let base_ransom = match archetype {
        // $8,000 ..= $25,000 in $100 steps (171 values)
        NpcArchetype::WealthyVip => 8_000 + (((h2 & 0xFFFF) as u32 % 171) * 100),
        // $5,000 ..= $16,000 in $100 steps (111 values)
        NpcArchetype::CartelTrafficker => 5_000 + (((h2 & 0xFFFF) as u32 % 111) * 100),
        // $350 ..= $2,200 in $50 steps (38 values)
        NpcArchetype::Civilian => 350 + (((h2 & 0xFFFF) as u32 % 38) * 50),
    };

    let bonus_kind = archetype.bonus_loot_kind();
    let bonus_value = match bonus_kind {
        // $2,500 ..= $6,000 in $100 steps
        BonusLootKind::JewelryBag => 2_500 + ((((h2 >> 16) & 0xFFFF) as u32 % 36) * 100),
        // $2,000 ..= $5,000 in $100 steps
        BonusLootKind::DrugBag => 2_000 + ((((h2 >> 16) & 0xFFFF) as u32 % 31) * 100),
        // $150 ..= $600 in $25 steps
        BonusLootKind::PersonalValuables => 150 + ((((h2 >> 16) & 0xFFFF) as u32 % 19) * 25),
    };

    let beg_offer = match archetype {
        // $120 ..= $750
        NpcArchetype::Civilian => 120 + ((((h2 >> 32) & 0xFFFF) as u32 % 64) * 10),
        // Wealthy/Cartel carry pocket valuables if you decide to shake them down and release
        NpcArchetype::WealthyVip => 450 + ((((h2 >> 32) & 0xFFFF) as u32 % 56) * 10),
        NpcArchetype::CartelTrafficker => 300 + ((((h2 >> 32) & 0xFFFF) as u32 % 46) * 10),
    };

    CaptiveProfile {
        archetype,
        base_ransom,
        bonus_kind,
        bonus_value,
        beg_offer,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResistanceOutcome {
    Complies,
    FightsBackArmed,
    FightsBackLeo,
}

fn evaluate_target_resistance(
    is_armed: bool,
    model_hash: u64,
    is_hostile: bool,
) -> ResistanceOutcome {
    if is_leo_or_security_model(model_hash) {
        ResistanceOutcome::FightsBackLeo
    } else if is_armed || is_hostile {
        ResistanceOutcome::FightsBackArmed
    } else {
        ResistanceOutcome::Complies
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CrowdWitnessResult {
    witnesses_panic: bool,
    raise_wanted_to: Option<u32>,
}

fn evaluate_crowd_witness_heat(
    witness_count: usize,
    crowd_witness_heat_enabled: bool,
    current_wanted: u32,
) -> CrowdWitnessResult {
    if !crowd_witness_heat_enabled || witness_count == 0 {
        return CrowdWitnessResult {
            witnesses_panic: false,
            raise_wanted_to: None,
        };
    }
    let raise_wanted_to = if witness_count >= CROWD_WANTED_THRESHOLD && current_wanted == 0 {
        Some(1)
    } else {
        None
    };
    CrowdWitnessResult {
        witnesses_panic: true,
        raise_wanted_to,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SafehouseProgress {
    current_ransom: u32,
    max_ransom: u32,
    heat_pct: u32,
    target_wanted_stars: u32,
}

/// Computes grown ransom (capped at 2.5x `base_ransom`) and police search heat escalation
/// for a captive held at a safehouse for `elapsed_ms`.
fn evaluate_safehouse_hold(
    base_ransom: u32,
    archetype: NpcArchetype,
    elapsed_ms: u64,
) -> SafehouseProgress {
    let max_ransom = (base_ransom as u64 * 5 / 2) as u32;
    let growth_per_min = archetype.safehouse_growth_per_min() as u64;
    let added = (elapsed_ms.saturating_mul(growth_per_min) / MS_PER_MINUTE) as u32;
    let current_ransom = base_ransom.saturating_add(added).min(max_ransom);

    let heat_per_min = archetype.safehouse_heat_per_min() as u64;
    let heat_pct = (elapsed_ms.saturating_mul(heat_per_min) / MS_PER_MINUTE).min(250) as u32;

    let target_wanted_stars = if heat_pct >= 200 {
        3
    } else if heat_pct >= 150 {
        2
    } else if heat_pct >= 100 {
        1
    } else {
        0
    };

    SafehouseProgress {
        current_ransom,
        max_ransom,
        heat_pct,
        target_wanted_stars,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandoffOutcome {
    PeacefulExchange,
    AmbushedWithCaptive,
    DoubleCrossAmbushNoCaptive,
    DoubleCrossAmbushCaptiveDead,
}

impl HandoffOutcome {
    #[cfg(test)]
    fn is_ambush(self) -> bool {
        !matches!(self, Self::PeacefulExchange)
    }
}

/// Evaluates whether a ransom handoff plays out peacefully or turns into a gunfight.
/// - Dead captive or arriving without captive ALWAYS triggers a double-cross ambush.
/// - Alive & present captive uses archetype + `AmbushRisk` roll (`roll_0_to_99` in `0..100`).
fn evaluate_handoff_outcome(
    captive_alive: bool,
    captive_present: bool,
    archetype: NpcArchetype,
    ambush_risk: AmbushRisk,
    roll_0_to_99: u8,
) -> HandoffOutcome {
    if !captive_alive {
        return HandoffOutcome::DoubleCrossAmbushCaptiveDead;
    }
    if !captive_present {
        return HandoffOutcome::DoubleCrossAmbushNoCaptive;
    }
    let chance = archetype.ambush_chance_pct(ambush_risk);
    if (roll_0_to_99 % 100) < chance {
        HandoffOutcome::AmbushedWithCaptive
    } else {
        HandoffOutcome::PeacefulExchange
    }
}

/// Seeds missing `[keys]` entries (`kidnap_npc = "5"`, `backseat_ambush = "6"`)
/// into `mods/viper_kidnap_ransom.toml`. Never overwrites existing user bindings or `[mod]` settings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;
    if cfg.get("keys.kidnap_npc").is_none() {
        cfg.set("keys.kidnap_npc", DEFAULT_KEY_KIDNAP_NPC);
        changed = true;
    }
    if cfg.get("keys.backseat_ambush").is_none() {
        cfg.set("keys.backseat_ambush", DEFAULT_KEY_BACKSEAT_AMBUSH);
        changed = true;
    }
    changed.then(|| cfg.to_toml())
}

#[cfg(not(test))]
fn parent_wide_dir(dir: &[u16]) -> Option<Vec<u16>> {
    let mut len = dir.len();
    while len > 0 && (dir[len - 1] == b'\\' as u16 || dir[len - 1] == b'/' as u16) {
        len -= 1;
    }
    if len == 0 {
        return None;
    }
    let cut = dir[..len]
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)?;
    Some(dir[..=cut].to_vec())
}

#[cfg(not(test))]
fn seed_keybindings_in_dir(base_dir: &[u16]) {
    if base_dir.is_empty() {
        return;
    }
    let mods_dir = sys::WidePath::join(&[base_dir], "mods");
    if sys::file_attributes(&mods_dir).is_none() {
        return;
    }
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_kidnap_ransom.toml");
    let existing = sys::read_file(&toml_path, 64 * 1024)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    if let Some(updated) = seed_missing_keybindings_toml(&existing) {
        let _ = sys::write_file_atomic(&toml_path, updated.as_bytes());
    }
}

#[cfg(not(test))]
fn ensure_launcher_keybindings_seeded() {
    let dir = sys::exe_dir();
    if dir.is_empty() {
        return;
    }
    seed_keybindings_in_dir(&dir);
    if let Some(parent) = parent_wide_dir(&dir) {
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_kidnap_ransom.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Runtime State
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum CaptiveMode {
    /// Held at gunpoint in front of the player, walked to a car (kept in place every frame).
    Grabbed { last_task_ms: u64 },
    /// Sitting in a car seat. Nothing moves them: they stay until the player takes them out.
    Seated { vehicle: ScriptHandle },
    /// Got out and is running; the kidnap key next to them grabs them again.
    Escaped { since_ms: u64 },
    /// Captive is secured at a safehouse/anchor spot; ransom grows & police heat rises.
    HeldAtSafehouse {
        anchor: Vec3,
        held_since_ms: u64,
        last_warn_heat: u32,
        last_stars_triggered: u32,
    },
    /// Captive died or got away: a ransom handoff can still be attempted, as a double-cross.
    Dead,
}

struct ActiveCaptive {
    handle: ScriptHandle,
    profile: CaptiveProfile,
    current_ransom: u32,
    mode: CaptiveMode,
    blip: Option<Blip>,
    safehouse_blip: Option<Blip>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BackseatPhase {
    Hiding {
        vehicle: ScriptHandle,
        seat: Seat,
        started_ms: u64,
        lured_driver: Option<ScriptHandle>,
        lured_ms: u64,
        spawned_driver: bool,
    },
    HoldingDriver {
        vehicle: ScriptHandle,
        seat: Seat,
        driver: ScriptHandle,
        spawned_driver: bool,
        dest: Vec3,
        leg_end: Vec3,
        last_drive_cmd_ms: u64,
        arrived: bool,
    },
}

struct HandoffMission {
    drop_pos: Vec3,
    drop_blip: Option<Blip>,
    phase: HandoffPhase,
    crew: Vec<ScriptHandle>,
    crew_blips: Vec<Blip>,
    ransom_payout: u32,
    bonus_kind: BonusLootKind,
    bonus_value: u32,
    archetype: NpcArchetype,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandoffPhase {
    EnRoute,
    CrewSpawned,
    AmbushActive,
    PeacefulComplete { completed_ms: u64 },
}

#[derive(Default)]
struct ModState {
    /// The hotkeys as the player reads them: kidnap, backseat ambush ("" before register).
    keys: (String, String),
    config: KidnapConfig,
    captive: Option<ActiveCaptive>,
    backseat: Option<BackseatPhase>,
    handoff: Option<HandoffMission>,
    tick_task: Option<TaskId>,
    /// The every-frame loop that keeps a grabbed captive in front of the player.
    grab_task: Option<TaskId>,
    total_ransoms_collected: u32,
    total_earned: u64,
    last_player_pos: Vec3,
}

// -------------------------------------------------------------------------------------------------
// Verified GTA VI Native & Geometry Helpers
// -------------------------------------------------------------------------------------------------

fn is_ped_human(g: &Game<'_>, ped: &Ped<'_>) -> bool {
    let Ok(h) = ped.handle() else {
        return false;
    };
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: verified GTA VI 1.0.2.1 native `(Handle) -> bool`.
    unsafe { g.call_by_hash(NATIVE_IS_PED_HUMAN, &a, 1) }
        .map(|r| r.bool())
        .unwrap_or(true)
}

fn secondary_player_ped_handle(g: &Game<'_>) -> Option<ScriptHandle> {
    let a = Args::new();
    // SAFETY: verified GTA VI 1.0.2.1 native `() -> Handle`.
    let h = unsafe { g.call_by_hash(NATIVE_VI_GET_SECONDARY_PLAYER_PED, &a, 1) }?.handle();
    if h.is_none() {
        None
    } else {
        Some(h)
    }
}

fn relationship_between_peds(g: &Game<'_>, ped1: ScriptHandle, ped2: ScriptHandle) -> u32 {
    let mut a = Args::new();
    a.handle(ped1).handle(ped2);
    // SAFETY: verified GTA VI 1.0.2.1 native `(Handle, Handle) -> u32`.
    unsafe { g.call_by_hash(NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS, &a, 1) }
        .map(|r| r.u32())
        .unwrap_or(3)
}

fn is_partner_ped(ped: &Ped<'_>, secondary_handle: Option<ScriptHandle>) -> bool {
    if let (Some(sh), Ok(ph)) = (secondary_handle, ped.handle()) {
        if ph == sh {
            return true;
        }
    }
    ped.model()
        .is_ok_and(|m| m == JASON_MODEL || m == LUCIA_MODEL)
}

fn is_ped_living(ped: &Ped<'_>) -> bool {
    ped.is_alive()
        && !ped.death_state().is_ok_and(|d| d.is_dead())
        && ped.health().is_ok_and(|hp| hp > 0)
}

fn resolve_ground_z(g: &Game<'_>, x: f32, y: f32, fallback_z: f32) -> f32 {
    if let Some(z) = engine::ground_z(Vec3::new(x, y, fallback_z + 60.0)) {
        return z + 0.5;
    }
    if let Ok(Some(hit)) = g.raycast(
        Vec3::new(x, y, fallback_z + 100.0),
        Vec3::new(x, y, fallback_z - 100.0),
        Hits::MAP,
        None,
    ) {
        return hit.position.z + 0.5;
    }
    if let Some(z) = engine::terrain_height(x, y) {
        return z + 0.5;
    }
    fallback_z
}

fn approx_sin(mut x: f32) -> f32 {
    for _ in 0..64 {
        if x > core::f32::consts::PI {
            x -= core::f32::consts::TAU;
        } else if x < -core::f32::consts::PI {
            x += core::f32::consts::TAU;
        } else {
            break;
        }
    }
    let s = if x < 0.0 { -1.0 } else { 1.0 };
    let a = if x < 0.0 { -x } else { x };
    let p = a * (core::f32::consts::PI - a);
    s * 16.0 * p / (5.0 * core::f32::consts::PI * core::f32::consts::PI - 4.0 * p)
}

fn approx_cos(x: f32) -> f32 {
    approx_sin(x + core::f32::consts::FRAC_PI_2)
}

fn sqrt_approx(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = if v > 1.0 { v * 0.5 } else { 1.0 };
    for _ in 0..12 {
        x = 0.5 * (x + v / x);
    }
    x
}

/// The point in front of a ped at `heading` (radians, GTA convention: 0 = north).
fn ahead_of(pos: Vec3, heading: f32, dist: f32) -> Vec3 {
    Vec3::new(pos.x - approx_sin(heading) * dist, pos.y + approx_cos(heading) * dist, pos.z)
}

/// The end of the next driving leg from `from` toward `dest`: `dest` itself when it is within
/// `DRIVE_LEG_M` plus a little, else a point `DRIVE_LEG_M` along the straight line. (The game's
/// drive task ignores far targets, so long trips are driven leg by leg.)
fn next_leg_xy(from: Vec3, dest: Vec3) -> (f32, f32) {
    let (dx, dy) = (dest.x - from.x, dest.y - from.y);
    let d = sqrt_approx(dx * dx + dy * dy);
    if d <= DRIVE_LEG_M + 20.0 || d <= 0.01 {
        return (dest.x, dest.y);
    }
    (from.x + dx / d * DRIVE_LEG_M, from.y + dy / d * DRIVE_LEG_M)
}

/// Which passenger seat a captive goes into: a back seat (passenger 1 and up) first. The front
/// passenger seat (0) only while someone sits at the wheel: with the wheel free, the game moves
/// a front passenger over to it.
fn pick_captive_seat(passenger_seats: u32, free: impl Fn(u8) -> bool, driver_taken: bool) -> Option<u8> {
    let n = passenger_seats.min(14) as u8;
    (1..n).find(|&i| free(i)).or_else(|| (n > 0 && driver_taken && free(0)).then_some(0))
}

/// A free back seat (passenger 1 and up) for the player's Backseat Ambush. Never the front
/// passenger seat: the game moves a player there over to the wheel.
fn pick_back_seat(passenger_seats: u32, free: impl Fn(u8) -> bool) -> Option<u8> {
    (1..passenger_seats.min(14) as u8).find(|&i| free(i))
}

fn captive_seat(veh: &viper::Vehicle<'_>) -> Option<Seat> {
    let seats = veh.passenger_seats().ok()?;
    let driver_taken = veh.driver().ok().flatten().is_some();
    pick_captive_seat(seats, |i| veh.is_seat_free(Seat::Passenger(i)).unwrap_or(false), driver_taken)
        .map(Seat::Passenger)
}

fn back_seat(veh: &viper::Vehicle<'_>) -> Option<Seat> {
    let seats = veh.passenger_seats().ok()?;
    pick_back_seat(seats, |i| veh.is_seat_free(Seat::Passenger(i)).unwrap_or(false)).map(Seat::Passenger)
}

/// Whether `ped` sits in `seat` of `veh`.
fn sits_in(veh: &viper::Vehicle<'_>, seat: Seat, ped: &Ped<'_>) -> bool {
    veh.occupant(seat).ok().flatten().is_some_and(|p| p.address() == ped.address())
}

/// A captive (or a driver held at gunpoint) goes into the player's relationship group. Measured
/// headless (2026-12-10): a civilian who was grabbed at gunpoint remembers it, and once in a car
/// they bail out (threat-response, flee, exit) as soon as the player gets in or aims; the old
/// version then warped them back in every 1.5 s. In the player's group they stay. The side effect
/// (they may move over to a free wheel when the player gets out) is handled in `tick_captive`.
fn calm_ped(ped: &Ped<'_>) {
    let _ = ped.set_relationship_group(RelationshipGroup::PLAYER);
}

fn pick_guard_weapon(g: &Game<'_>, archetype: NpcArchetype, idx: usize) -> Option<Weapon> {
    let weapons = g.weapons();
    let preferred_group = match (archetype, idx % 2) {
        (NpcArchetype::CartelTrafficker, 0) => "Rifle",
        (NpcArchetype::CartelTrafficker, _) => "SMG",
        (NpcArchetype::WealthyVip, 0) => "SMG",
        _ => "Pistol",
    };
    weapons
        .iter()
        .find(|w| w.group == preferred_group)
        .or_else(|| weapons.iter().find(|w| w.group == "Pistol"))
        .or_else(|| weapons.first())
        .map(|w| w.weapon)
}

fn pick_human_spawn_model(g: &Game<'_>, near: Vec3, idx: usize) -> Model {
    let sec = secondary_player_ped_handle(g);
    let me_h = g.player().ok().and_then(|p| p.handle().ok());
    let mut loaded: Vec<Model> = Vec::new();
    for ped in g.peds_near(near, 90.0) {
        if me_h.is_some() && ped.handle().ok() == me_h {
            continue;
        }
        if is_partner_ped(&ped, sec) || !is_ped_human(g, &ped) {
            continue;
        }
        if let Ok(m) = ped.model() {
            if !loaded.contains(&m) {
                loaded.push(m);
            }
        }
        if loaded.len() >= 8 {
            break;
        }
    }
    if !loaded.is_empty() {
        return loaded[idx % loaded.len()];
    }
    Model::from_hash(VERIFIED_HUMAN_FALLBACK_MODELS[idx % VERIFIED_HUMAN_FALLBACK_MODELS.len()])
}

// -------------------------------------------------------------------------------------------------
// Store Persistence
// -------------------------------------------------------------------------------------------------

fn load_config(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    let store = g.store();
    let mut st = state.borrow_mut();
    if let Some(v) = store.get_bool(KEY_CROWD_WITNESS_HEAT) {
        st.config.crowd_witness_heat = v;
    }
    if let Some(v) = store.get_i64(KEY_AMBUSH_RISK) {
        st.config.ambush_risk = AmbushRisk::from_u64(v.max(0) as u64);
    }
}

fn save_config(g: &Game<'_>, cfg: KidnapConfig) {
    let store = g.store();
    let _ = store.set(KEY_CROWD_WITNESS_HEAT, cfg.crowd_witness_heat);
    let _ = store.set(KEY_AMBUSH_RISK, cfg.ambush_risk.to_u64());
    let _ = store.save();
}

// -------------------------------------------------------------------------------------------------
// Cleanup Helpers
// -------------------------------------------------------------------------------------------------

fn clear_captive_blips(g: &Game<'_>, cap: &mut ActiveCaptive) {
    if let Some(b) = cap.blip.take() {
        let _ = g.remove_blip(b);
    }
    if let Some(b) = cap.safehouse_blip.take() {
        let _ = g.remove_blip(b);
    }
}

/// Lets a captive go: out of the car, back to being a civilian, running from the player.
fn let_captive_go(g: &Game<'_>, ped: &Ped<'_>, flee: bool) {
    if !is_ped_living(ped) {
        return;
    }
    let _ = ped.set_can_ragdoll(true);
    if let Ok(Some(veh)) = ped.vehicle() {
        let _ = ped.leave_vehicle(&veh);
        if !flee {
            return;
        }
    } else {
        let _ = ped.clear_tasks();
    }
    match (flee, g.player()) {
        (true, Ok(me)) => {
            let _ = ped.flee_from(&me.entity());
        }
        _ => {
            let _ = ped.wander();
        }
    }
}

fn cleanup_handoff(g: &Game<'_>, handoff: &mut HandoffMission, delete_crew: bool) {
    if let Some(b) = handoff.drop_blip.take() {
        let _ = g.remove_blip(b);
    }
    for b in handoff.crew_blips.drain(..) {
        let _ = g.remove_blip(b);
    }
    for h in handoff.crew.drain(..) {
        if let Some(ped) = g.ped_from_handle(h) {
            if delete_crew {
                let _ = ped.entity().delete();
            } else if is_ped_living(&ped) {
                let _ = ped.clear_tasks();
                let _ = ped.wander();
            }
        }
    }
}

fn cleanup_backseat(g: &Game<'_>, backseat: &mut Option<BackseatPhase>, delete_spawned: bool) {
    if let Some(phase) = backseat.take() {
        match phase {
            BackseatPhase::Hiding {
                lured_driver: Some(dh),
                spawned_driver,
                ..
            }
            | BackseatPhase::HoldingDriver {
                driver: dh,
                spawned_driver,
                ..
            } => {
                if let Some(ped) = g.ped_from_handle(dh) {
                    if delete_spawned && spawned_driver {
                        let _ = ped.entity().delete();
                    } else if is_ped_living(&ped) {
                        let _ = ped.clear_tasks();
                        let _ = ped.wander();
                    }
                }
            }
            _ => {}
        }
    }
}

fn cleanup_all(g: &Game<'_>, state: &Rc<RefCell<ModState>>, delete_spawned: bool) {
    let grab_task = state.borrow_mut().grab_task.take();
    if let Some(id) = grab_task {
        g.cancel(id);
    }
    let mut st = state.borrow_mut();
    if let Some(mut cap) = st.captive.take() {
        clear_captive_blips(g, &mut cap);
        if let Some(ped) = g.ped_from_handle(cap.handle) {
            let_captive_go(g, &ped, false);
        }
    }
    if let Some(mut ho) = st.handoff.take() {
        cleanup_handoff(g, &mut ho, delete_spawned);
    }
    cleanup_backseat(g, &mut st.backseat, delete_spawned);
}

// -------------------------------------------------------------------------------------------------
// The kidnap key: grab, shove into a car, call for the ransom
// -------------------------------------------------------------------------------------------------

/// What the kidnap key does right now, for the menu row and the hints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KidnapStep {
    Grab,
    ShoveIn,
    CallRansom,
    ShowDrop,
    Regrab,
    TakeDriver,
}

impl KidnapStep {
    fn label(self) -> &'static str {
        match self {
            Self::Grab => "Grab Nearby NPC (Gun Drawn)",
            Self::ShoveIn => "Shove Captive into Car",
            Self::CallRansom => "Call the Family for Ransom",
            Self::ShowDrop => "Show the Ransom Drop",
            Self::Regrab => "Grab Your Captive Again",
            Self::TakeDriver => "Take the Driver Hostage",
        }
    }
}

fn kidnap_step(st: &ModState) -> KidnapStep {
    let live_captive = st.captive.as_ref().filter(|c| !matches!(c.mode, CaptiveMode::Dead));
    match live_captive.map(|c| c.mode) {
        Some(CaptiveMode::Grabbed { .. }) => KidnapStep::ShoveIn,
        Some(CaptiveMode::Seated { .. }) if st.handoff.is_some() => KidnapStep::ShowDrop,
        Some(CaptiveMode::Seated { .. }) => KidnapStep::CallRansom,
        Some(_) => KidnapStep::Regrab,
        None if matches!(st.backseat, Some(BackseatPhase::HoldingDriver { .. })) => KidnapStep::TakeDriver,
        None => KidnapStep::Grab,
    }
}

/// The next thing to do, in one line (menu status description and hints).
fn next_step_hint(st: &ModState) -> String {
    let (k, b) = (&st.keys.0, &st.keys.1);
    if let Some(ho) = &st.handoff {
        return match ho.phase {
            HandoffPhase::EnRoute | HandoffPhase::CrewSpawned => format!(
                "Drive to the yellow Ransom Drop marker (GPS is set) with your captive alive in the car. {k}: show the drop again."
            ),
            HandoffPhase::AmbushActive => String::from("Ambush! Take out the red-marked crew to grab the ransom."),
            HandoffPhase::PeacefulComplete { .. } => String::from("Ransom collected. Grab someone new any time."),
        };
    }
    match st.captive.as_ref().map(|c| c.mode) {
        Some(CaptiveMode::Grabbed { .. }) => format!(
            "Walk your captive to a car and press {k} to shove them into the back seat (or get in: they go in the back)."
        ),
        Some(CaptiveMode::Seated { .. }) => format!(
            "Captive is in the car. Press {k} to call the family: you get a ransom drop-off point on the map."
        ),
        Some(CaptiveMode::Escaped { .. }) => format!("Your captive is running! Catch up and press {k} next to them."),
        Some(CaptiveMode::HeldAtSafehouse { .. }) => format!(
            "Captive held here: the ransom grows, so does police heat. Press {k} next to them to take them with you."
        ),
        Some(CaptiveMode::Dead) => String::from(
            "Captive gone. Demand Ransom anyway for a double-cross shootout, or Release to clear it.",
        ),
        None => match st.backseat {
            Some(BackseatPhase::Hiding { .. }) => format!("Stay in the back seat: the owner comes to drive. {b}: cancel."),
            Some(BackseatPhase::HoldingDriver { arrived: false, .. }) => format!(
                "The driver takes you to your waypoint. {b}: re-route to a new waypoint, {k}: take the driver hostage."
            ),
            Some(BackseatPhase::HoldingDriver { arrived: true, .. }) => format!(
                "Arrived. {k}: take the driver hostage, {b}: drive on to a new waypoint, or get out."
            ),
            None => format!(
                "Draw a gun and press {k} next to someone to grab them, or press {b} next to a parked 4-door car to hide in the back."
            ),
        },
    }
}

fn action_kidnap_key(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let step = kidnap_step(&state.borrow());
    match step {
        KidnapStep::Grab => grab_new_captive(g, state),
        KidnapStep::ShoveIn => shove_captive_in(g, state, None),
        KidnapStep::CallRansom => action_demand_ransom(g, state),
        KidnapStep::ShowDrop => show_drop(g, state),
        KidnapStep::Regrab => regrab_captive(g, state),
        KidnapStep::TakeDriver => take_driver_hostage(g, state),
    }
}

fn show_drop(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me_pos = g.player()?.position()?;
    let Some(drop_pos) = state.borrow().handoff.as_ref().map(|h| h.drop_pos) else {
        return Ok(());
    };
    let _ = g.set_waypoint(drop_pos);
    g.notify(&format!(
        "Ransom drop: {}m away (yellow marker, GPS set).",
        me_pos.distance(drop_pos) as u32
    ))
}

/// The closest living human NPC (not the player or the partner) within `range` of `at`.
fn nearest_grabbable<'g>(g: &'g Game<'g>, at: Vec3, range: f32, me_h: ScriptHandle) -> Option<Ped<'g>> {
    let sec_h = secondary_player_ped_handle(g);
    let mut best: Option<(f32, Ped<'_>)> = None;
    for ped in g.peds_near(at, range) {
        let Ok(ph) = ped.handle() else { continue };
        if ph == me_h || is_partner_ped(&ped, sec_h) {
            continue;
        }
        if !is_ped_living(&ped) || !is_ped_human(g, &ped) || ped.vehicle().ok().flatten().is_some() {
            continue;
        }
        let Ok(pos) = ped.position() else { continue };
        let d = at.distance(pos);
        if d <= range && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, ped));
        }
    }
    best.map(|(_, p)| p)
}

/// Takes hold of `target` in front of the player and starts the every-frame hold.
fn start_grab(g: &Game<'_>, state: &Rc<RefCell<ModState>>, me: &viper::Player<'_>, target: &Ped<'_>) {
    let _ = target.clear_tasks();
    let _ = target.set_can_ragdoll(false);
    let _ = target.stand_still(Some(800));
    if let (Ok(pos), Ok(heading)) = (me.position(), me.heading()) {
        let _ = target.entity().set_position(ahead_of(pos, heading, GRAB_HOLD_OFFSET_M));
        let _ = target.entity().set_heading(heading);
    }
    ensure_grab_loop(g, state);
}

fn grab_new_captive(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let me_h = me.handle()?;

    if me.vehicle().ok().flatten().is_some() {
        return g.notify("Get out of the car to grab someone (or use Backseat Ambush).");
    }
    let Some(target) = nearest_grabbable(g, me_pos, GRAB_RANGE_M, me_h) else {
        return g.notify(&format!("Nobody within {GRAB_RANGE_M:.0}m to grab. Get right next to them."));
    };

    let target_h = target.handle()?;
    let target_model = target.model().map(|m| m.hash()).unwrap_or(0);
    let target_armed = target.is_armed().unwrap_or(false);
    let target_hostile = relationship_between_peds(g, target_h, me_h) == REL_HATE;

    // 1. Armed / LEO / security targets fight back.
    match evaluate_target_resistance(target_armed, target_model, target_hostile) {
        ResistanceOutcome::FightsBackLeo => {
            let _ = target.clear_tasks();
            let _ = target.fight(&me);
            let _ = g.subtitle("Target is law enforcement / security and is fighting back!", 3500);
            return Ok(());
        }
        ResistanceOutcome::FightsBackArmed => {
            let _ = target.clear_tasks();
            let _ = target.fight(&me);
            let _ = g.subtitle("Target is armed and fighting back!", 3500);
            return Ok(());
        }
        ResistanceOutcome::Complies => {}
    }

    // 2. Nobody goes along with empty hands: they shove you off and run.
    if !me.is_armed().unwrap_or(false) {
        let _ = target.clear_tasks();
        let _ = target.flee_from(&me.entity());
        let _ = g.subtitle("They pulled free and ran. Draw a gun first, then grab them.", 4000);
        return Ok(());
    }

    // 3. Crowd witnesses within 25m panic and may call the cops.
    let cfg = state.borrow().config;
    let sec_h = secondary_player_ped_handle(g);
    let mut witnesses: Vec<Ped<'_>> = Vec::new();
    for ped in g.peds_near(me_pos, WITNESS_RADIUS_M) {
        let Ok(ph) = ped.handle() else { continue };
        if ph == me_h || ph == target_h || is_partner_ped(&ped, sec_h) {
            continue;
        }
        if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
            continue;
        }
        witnesses.push(ped);
    }
    let current_wanted = me.wanted_level().unwrap_or(0);
    let crowd_res = evaluate_crowd_witness_heat(witnesses.len(), cfg.crowd_witness_heat, current_wanted);
    if crowd_res.witnesses_panic {
        for w in witnesses.iter().take(12) {
            let _ = w.flee_from(&me.entity());
        }
    }
    if let Some(stars) = crowd_res.raise_wanted_to {
        let _ = me.set_wanted_level(stars);
    }

    // 4. Who they are and what they are worth.
    let near_vehicle = g.nearest_vehicle(VEHICLE_SEARCH_RANGE_M).is_ok();
    let in_interior = target.entity().interior().ok().flatten().is_some();
    let profile = classify_npc(target_model, near_vehicle, in_interior);

    // 5. Take hold of them.
    start_grab(g, state, &me, &target);
    let blip = g.add_blip_on_ped(BlipType::LOCATION, &target).ok();
    if let Some(b) = blip {
        let _ = g.set_blip_style(b, BlipType::BLUE, true);
        let _ = g.set_blip_name(b, "Captive");
    }
    let now = g.now_ms();
    let key = {
        let mut st = state.borrow_mut();
        if let Some(mut old) = st.captive.take() {
            clear_captive_blips(g, &mut old);
        }
        st.captive = Some(ActiveCaptive {
            handle: target_h,
            profile,
            current_ransom: profile.base_ransom,
            mode: CaptiveMode::Grabbed { last_task_ms: now },
            blip,
            safehouse_blip: None,
        });
        st.keys.0.clone()
    };

    let crowd_note = if crowd_res.raise_wanted_to.is_some() {
        format!(" {} witnesses called the cops!", witnesses.len())
    } else if crowd_res.witnesses_panic {
        format!(" {} witnesses fled.", witnesses.len())
    } else {
        String::new()
    };
    let worth = match profile.archetype {
        NpcArchetype::Civilian => format!("${} ransom (or ${} if you let them beg)", profile.base_ransom, profile.beg_offer),
        _ => format!("${} ransom + {} (${})", profile.base_ransom, profile.bonus_kind.label(), profile.bonus_value),
    };
    let _ = g.notify(&format!("Grabbed a {}: {worth}.{crowd_note}", profile.archetype.label()));
    let _ = g.subtitle(
        &format!("Walk them to a car and press {key} to shove them into the back seat."),
        5000,
    );
    viper::log!("kidnap-ransom: grabbed {} ({worth})", profile.archetype.label());
    Ok(())
}

/// The kidnap key next to a captive who got away or is held at the safehouse: take hold again.
fn regrab_captive(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let handle = match state.borrow().captive.as_ref() {
        Some(c) => c.handle,
        None => return Ok(()),
    };
    let Some(ped) = g.ped_from_handle(handle).filter(is_ped_living) else {
        if let Some(c) = state.borrow_mut().captive.as_mut() {
            c.mode = CaptiveMode::Dead;
        }
        return g.notify("Your captive is gone.");
    };
    if me.vehicle().ok().flatten().is_some() {
        return g.notify("Get out of the car to grab your captive.");
    }
    let dist = ped.position().map(|p| p.distance(me_pos)).unwrap_or(999.0);
    if dist > GRAB_RANGE_M + 0.5 {
        return g.notify(&format!("Your captive is {}m away: get right next to them.", dist as u32));
    }
    if !me.is_armed().unwrap_or(false) {
        return g.notify("Draw a gun first.");
    }
    if let Ok(Some(veh)) = ped.vehicle() {
        let _ = ped.leave_vehicle_warp(&veh);
    }
    start_grab(g, state, &me, &ped);
    let now = g.now_ms();
    let key = {
        let mut st = state.borrow_mut();
        let key = st.keys.0.clone();
        if let Some(cap) = st.captive.as_mut() {
            if let Some(b) = cap.safehouse_blip.take() {
                let _ = g.remove_blip(b);
            }
            if matches!(cap.mode, CaptiveMode::HeldAtSafehouse { .. }) {
                cap.profile.base_ransom = cap.current_ransom;
            }
            cap.mode = CaptiveMode::Grabbed { last_task_ms: now };
        }
        key
    };
    let _ = g.subtitle(&format!("Got them. Walk them to a car and press {key} to shove them in."), 4000);
    Ok(())
}

/// Puts the grabbed captive into a car's back seat: `into` (the car the player just got into),
/// else the closest car within reach.
fn shove_captive_in(g: &Game<'_>, state: &Rc<RefCell<ModState>>, into: Option<viper::Vehicle<'_>>) -> Result<()> {
    let handle = match state.borrow().captive.as_ref() {
        Some(c) if matches!(c.mode, CaptiveMode::Grabbed { .. }) => c.handle,
        _ => return Ok(()),
    };
    let Some(ped) = g.ped_from_handle(handle).filter(is_ped_living) else {
        return Ok(());
    };
    let veh = match into {
        Some(v) => v,
        None => match g.nearest_vehicle(SHOVE_CAR_RANGE_M) {
            Ok(v) => v,
            Err(_) => {
                return g.notify(&format!(
                    "No car within {SHOVE_CAR_RANGE_M:.0}m. Walk your captive to one (or Hold at Safehouse from the menu)."
                ))
            }
        },
    };
    let Some(seat) = captive_seat(&veh) else {
        return g.notify("No free back seat in that car. Try another one.");
    };
    let _ = ped.set_can_ragdoll(true);
    let _ = ped.clear_tasks();
    ped.put_in_vehicle(&veh, seat)?;
    calm_ped(&ped);
    let veh_h = veh.handle()?;
    // From outside the car (the key): you jump in behind the wheel too. A captive left in a car
    // without you would climb out after you.
    let outside = g.player().ok().is_some_and(|me| me.vehicle().ok().flatten().is_none());
    if outside && veh.is_seat_free(Seat::Driver).unwrap_or(false) {
        take_the_wheel(g, veh_h, 0);
    }
    let key = {
        let mut st = state.borrow_mut();
        if let Some(cap) = st.captive.as_mut() {
            cap.mode = CaptiveMode::Seated { vehicle: veh_h };
        }
        st.keys.0.clone()
    };
    let _ = g.subtitle(
        &format!("Captive is in the back seat. Press {key} to call the family and get a ransom drop-off point."),
        5500,
    );
    viper::log!("kidnap-ransom: captive seated in passenger seat {}", seat.script_index());
    Ok(())
}

/// The kidnap key in a Backseat Ambush: the driver becomes your captive (moved to a back seat)
/// and you take the wheel.
fn take_driver_hostage(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let Some(BackseatPhase::HoldingDriver { vehicle, driver, .. }) = state.borrow().backseat else {
        return Ok(());
    };
    let (Some(veh), Some(drv)) = (g.vehicle_from_handle(vehicle), g.ped_from_handle(driver).filter(is_ped_living)) else {
        return g.notify("The driver is gone.");
    };
    let model = drv.model().map(|m| m.hash()).unwrap_or(0);
    let profile = classify_npc(model, true, false);
    let _ = drv.clear_tasks();
    // A free back seat; else the front passenger seat (the player takes the wheel right away, so
    // the game has no empty wheel to move them to).
    let seat = back_seat(&veh).or_else(|| veh.is_seat_free(Seat::Passenger(0)).unwrap_or(false).then_some(Seat::Passenger(0)));
    let Some(seat) = seat else {
        return g.notify("No free seat to move the driver to.");
    };
    drv.put_in_vehicle(&veh, seat)?;
    calm_ped(&drv);
    // A frame or two after the wheel frees up: in the same frame the game throws the player out.
    g.after(500, move |g| {
        take_the_wheel(g, vehicle, 0);
        Ok(())
    });
    let blip = g.add_blip_on_ped(BlipType::LOCATION, &drv).ok();
    if let Some(b) = blip {
        let _ = g.set_blip_style(b, BlipType::BLUE, true);
        let _ = g.set_blip_name(b, "Captive");
    }
    let key = {
        let mut st = state.borrow_mut();
        st.backseat = None;
        if let Some(mut old) = st.captive.take() {
            clear_captive_blips(g, &mut old);
        }
        st.captive = Some(ActiveCaptive {
            handle: driver,
            profile,
            current_ransom: profile.base_ransom,
            mode: CaptiveMode::Seated { vehicle },
            blip,
            safehouse_blip: None,
        });
        st.keys.0.clone()
    };
    let _ = g.subtitle(
        &format!(
            "The driver ({}) is your captive now and you have the wheel. Press {key} to call for the ransom.",
            profile.archetype.label()
        ),
        5500,
    );
    Ok(())
}

/// Puts the player behind the wheel of `vehicle`. The game sometimes refuses for a moment right
/// after the wheel frees up, so it tries again a few times.
fn take_the_wheel(g: &Game<'_>, vehicle: ScriptHandle, attempt: u32) {
    let (Ok(me), Some(v)) = (g.player(), g.vehicle_from_handle(vehicle)) else { return };
    if sits_in(&v, Seat::Driver, &me) {
        return;
    }
    match me.enter(&v) {
        Ok(()) => {
            viper::log!("kidnap-ransom: player at the wheel (attempt {attempt})");
            // Check it held.
            if attempt < 5 {
                g.after(1500, move |g| {
                    take_the_wheel(g, vehicle, attempt + 1);
                    Ok(())
                });
            }
        }
        Err(e) if attempt < 5 => {
            viper::log!("kidnap-ransom: wheel refused ({e:?}), again");
            g.after(400, move |g| {
                take_the_wheel(g, vehicle, attempt + 1);
                Ok(())
            });
        }
        Err(e) => viper::log!("kidnap-ransom: could not take the wheel: {e:?}"),
    }
}

fn ensure_grab_loop(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    if state.borrow().grab_task.is_some() {
        return;
    }
    let st = Rc::clone(state);
    let id = g.every(GRAB_TICK_MS, move |g| tick_grab(g, &st));
    state.borrow_mut().grab_task = Some(id);
}

/// Every frame while a captive is grabbed: keeps them right in front of the player.
fn tick_grab(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<Flow> {
    let grabbed = match state.borrow().captive.as_ref() {
        Some(c) => match c.mode {
            CaptiveMode::Grabbed { last_task_ms } => Some((c.handle, last_task_ms)),
            _ => None,
        },
        None => None,
    };
    let Some((handle, last_task_ms)) = grabbed else {
        state.borrow_mut().grab_task = None;
        return Ok(Flow::Stop);
    };
    let Ok(me) = g.player() else {
        return Ok(Flow::Continue);
    };
    let now = g.now_ms();
    let Some(ped) = g.ped_from_handle(handle).filter(is_ped_living) else {
        let mut st = state.borrow_mut();
        if let Some(cap) = st.captive.as_mut() {
            cap.mode = CaptiveMode::Dead;
            clear_captive_blips(g, cap);
        }
        let _ = g.subtitle("Your captive is down.", 3500);
        return Ok(Flow::Continue);
    };

    // The player got into a car: the captive goes into its back seat.
    if let Ok(Some(veh)) = me.vehicle() {
        if captive_seat(&veh).is_some() {
            let _ = shove_captive_in(g, state, Some(veh));
        } else {
            let _ = ped.set_can_ragdoll(true);
            let _ = ped.flee_from(&me.entity());
            if let Some(cap) = state.borrow_mut().captive.as_mut() {
                cap.mode = CaptiveMode::Escaped { since_ms: now };
            }
            let _ = g.subtitle("No seat for your captive in this car: they got away from you!", 4000);
        }
        return Ok(Flow::Continue);
    }
    if !me.is_alive() {
        let _ = ped.set_can_ragdoll(true);
        if let Some(cap) = state.borrow_mut().captive.as_mut() {
            cap.mode = CaptiveMode::Escaped { since_ms: now };
        }
        return Ok(Flow::Continue);
    }

    let (Ok(my_pos), Ok(heading)) = (me.position(), me.heading()) else {
        return Ok(Flow::Continue);
    };
    let target = ahead_of(my_pos, heading, GRAB_HOLD_OFFSET_M);
    let cur = ped.position().unwrap_or(target);
    let next = if cur.distance(target) >= GRAB_SNAP_DIST_M {
        target
    } else {
        Vec3::new(
            cur.x + (target.x - cur.x) * GRAB_LERP,
            cur.y + (target.y - cur.y) * GRAB_LERP,
            cur.z + (target.z - cur.z) * GRAB_LERP,
        )
    };
    let _ = ped.entity().set_position(next);
    let _ = ped.entity().set_heading(heading);
    if let Ok(v) = me.velocity() {
        let _ = ped.entity().set_velocity(v);
    }
    if now.saturating_sub(last_task_ms) >= GRAB_TASK_REFRESH_MS {
        let _ = ped.clear_tasks();
        let _ = ped.stand_still(Some(GRAB_TASK_REFRESH_MS as u32 + 300));
        if let Some(cap) = state.borrow_mut().captive.as_mut() {
            cap.mode = CaptiveMode::Grabbed { last_task_ms: now };
        }
    }
    Ok(Flow::Continue)
}

// -------------------------------------------------------------------------------------------------
// Backseat Ambush
// -------------------------------------------------------------------------------------------------

/// Backseat Ambush (`backseat_ambush`): slip into a parked car's back seat, wait for the owner
/// (or hold the driver at gunpoint) and have them drive you to your map waypoint.
fn action_backseat_ambush(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let now = g.now_ms();

    let existing = state.borrow().backseat;
    if let Some(phase) = existing {
        match phase {
            BackseatPhase::Hiding { .. } => {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                let _ = me.leave_any_vehicle(0, false);
                return g.notify("Cancelled backseat ambush.");
            }
            BackseatPhase::HoldingDriver {
                vehicle,
                seat,
                driver,
                spawned_driver,
                ..
            } => {
                if let (Some(veh), Some(drv)) = (g.vehicle_from_handle(vehicle), g.ped_from_handle(driver)) {
                    let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
                    let leg_end = order_drive_leg(g, &drv, &veh, me_pos, dest);
                    state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                        vehicle,
                        seat,
                        driver,
                        spawned_driver,
                        dest,
                        leg_end,
                        last_drive_cmd_ms: now,
                        arrived: false,
                    });
                    let _ = g.subtitle(
                        &format!("Gun to their head: \"Drive!\" Heading {}m to your waypoint.", me_pos.distance(dest) as u32),
                        3500,
                    );
                    return Ok(());
                }
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return g.notify("Backseat ambush ended.");
            }
        }
    }

    if me.vehicle().ok().flatten().is_some() {
        return g.notify("Get out first: Backseat Ambush starts next to a parked car.");
    }
    let Ok(veh) = g.nearest_vehicle(BACKSEAT_CAR_RANGE_M) else {
        return g.notify("No car within 8m for Backseat Ambush.");
    };
    if veh.speed().unwrap_or(0.0) > 2.5 {
        return g.notify("That car is moving: pick a parked or stopped one.");
    }
    // A real back seat behind its own door: the back of a 2-door car is reached through the
    // front, and the game moves a player sat there over to the wheel (measured headless: a
    // 2-door reports 4 doors with hood and trunk, a 4-door 6).
    let rear_doors = veh.door_count().unwrap_or(0) >= 6;
    let Some(seat) = back_seat(&veh).filter(|_| rear_doors) else {
        return g.notify("Backseat Ambush needs a 4-door car with a free back seat.");
    };
    let veh_h = veh.handle()?;
    let existing_driver = veh.driver().ok().flatten();

    // Slip into the back seat.
    me.put_in_vehicle(&veh, seat)?;

    if let Some(drv) = existing_driver {
        let drv_h = drv.handle()?;
        let _ = drv.clear_tasks();
        let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
        let leg_end = order_drive_leg(g, &drv, &veh, me_pos, dest);
        state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
            vehicle: veh_h,
            seat,
            driver: drv_h,
            spawned_driver: false,
            dest,
            leg_end,
            last_drive_cmd_ms: now,
            arrived: false,
        });
        let _ = g.subtitle("You slipped into the back seat with a gun on the driver: \"Drive!\"", 4500);
    } else {
        state.borrow_mut().backseat = Some(BackseatPhase::Hiding {
            vehicle: veh_h,
            seat,
            started_ms: now,
            lured_driver: None,
            lured_ms: 0,
            spawned_driver: false,
        });
        let _ = g.subtitle("Hiding in the back seat. Wait for the owner, and set a map waypoint.", 4500);
    }
    Ok(())
}

fn resolve_backseat_destination(g: &Game<'_>, from: Vec3, heading: f32) -> Vec3 {
    if let Some((wx, wy)) = g.waypoint() {
        let wz = resolve_ground_z(g, wx, wy, from.z);
        return Vec3::new(wx, wy, wz);
    }
    // No waypoint: 350m ahead.
    let t = ahead_of(from, heading, 350.0);
    Vec3::new(t.x, t.y, resolve_ground_z(g, t.x, t.y, from.z))
}

/// Orders the driver to the end of the next leg toward `dest`; returns that point.
fn order_drive_leg(g: &Game<'_>, drv: &Ped<'_>, veh: &viper::Vehicle<'_>, from: Vec3, dest: Vec3) -> Vec3 {
    let (x, y) = next_leg_xy(from, dest);
    let leg_end = if x == dest.x && y == dest.y {
        dest
    } else {
        Vec3::new(x, y, resolve_ground_z(g, x, y, from.z))
    };
    let _ = veh.set_engine_on(true, true, false);
    let _ = drv.drive_to(veh, leg_end, BACKSEAT_DRIVE_SPEED_MPS, DrivingStyle::NORMAL, 10.0);
    leg_end
}

/// Whether the player still sits in `seat` of `veh`; puts them back once when the game moved
/// them (e.g. over to the wheel). False when they left the car.
fn keep_player_in_seat(me: &viper::Player<'_>, veh: &viper::Vehicle<'_>, seat: Seat) -> bool {
    let in_this_car = me.vehicle().ok().flatten().is_some_and(|v| v.address() == veh.address());
    if !in_this_car {
        return false;
    }
    if !sits_in(veh, seat, me) && sits_in(veh, Seat::Driver, me) {
        viper::log!("kidnap-ransom: the game moved the player to the wheel; back to the back seat");
        let _ = me.put_in_vehicle(veh, seat);
    }
    true
}

// -------------------------------------------------------------------------------------------------
// Safehouse, ransom, release
// -------------------------------------------------------------------------------------------------

/// Hold the captive here (they stay put; the ransom grows while police heat rises), or take
/// them back from the safehouse.
fn action_hold_at_safehouse(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let now = g.now_ms();

    let (handle, mode) = match state.borrow().captive.as_ref() {
        Some(c) => (c.handle, c.mode),
        None => return g.notify("No captive to hold at a safehouse."),
    };
    if matches!(mode, CaptiveMode::Dead) {
        return g.notify("Your captive is gone: nobody to hold.");
    }
    if matches!(mode, CaptiveMode::HeldAtSafehouse { .. }) {
        return regrab_captive(g, state);
    }
    let Some(ped) = g.ped_from_handle(handle).filter(is_ped_living) else {
        if let Some(c) = state.borrow_mut().captive.as_mut() {
            c.mode = CaptiveMode::Dead;
        }
        return g.notify("Your captive is gone.");
    };
    let dist = ped.position().map(|p| p.distance(me_pos)).unwrap_or(999.0);
    if dist > SAFEHOUSE_REACH_M {
        return g.notify(&format!("Your captive is {}m away: get next to them (or their car) first.", dist as u32));
    }
    if me.vehicle().ok().flatten().is_some() {
        return g.notify("Get out of the car where you want to hold your captive.");
    }

    let anchor = me.ahead(1.5).unwrap_or(me_pos);
    if let Ok(Some(veh)) = ped.vehicle() {
        let _ = ped.leave_vehicle_warp(&veh);
    }
    let _ = ped.set_can_ragdoll(true);
    let _ = ped.clear_tasks();
    let _ = ped.teleport(anchor);
    let _ = ped.stand_still(None);

    let sh_blip = g.add_blip(BlipType::LOCATION, anchor).ok();
    if let Some(b) = sh_blip {
        let _ = g.set_blip_style(b, BlipType::PINK, true);
        let _ = g.set_blip_name(b, "Safehouse Hold");
    }
    let mut st = state.borrow_mut();
    let Some(cap) = st.captive.as_mut() else { return Ok(()) };
    cap.safehouse_blip = sh_blip;
    cap.profile.base_ransom = cap.current_ransom; // keep any previously grown base
    cap.mode = CaptiveMode::HeldAtSafehouse {
        anchor,
        held_since_ms: now,
        last_warn_heat: 0,
        last_stars_triggered: 0,
    };
    let max_r = (cap.profile.base_ransom as u64 * 5 / 2) as u32;
    let msg = format!(
        "Holding {} here! Ransom grows +${}/min (up to ${}), but police heat will rise.",
        cap.profile.archetype.label(),
        cap.profile.archetype.safehouse_growth_per_min(),
        max_r
    );
    let _ = g.subtitle(&msg, 5000);
    Ok(())
}

/// The ransom call: the family names a drop-off point (map waypoint if >= 60m away, else
/// 250-500m away), marked on the map with GPS.
fn action_demand_ransom(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let now = g.now_ms();

    let (archetype, ransom_payout, bonus_kind, bonus_value, captive_dead) = {
        let st = state.borrow();
        if st.handoff.is_some() {
            drop(st);
            return show_drop(g, state);
        }
        let Some(cap) = &st.captive else {
            return g.notify("Kidnap someone first, then call for the ransom.");
        };
        (
            cap.profile.archetype,
            cap.current_ransom,
            cap.profile.bonus_kind,
            cap.profile.bonus_value,
            matches!(cap.mode, CaptiveMode::Dead),
        )
    };

    let drop_pos = if let Some((wx, wy)) = g.waypoint() {
        let wz = resolve_ground_z(g, wx, wy, me_pos.z);
        let wp = Vec3::new(wx, wy, wz);
        if me_pos.distance(wp) >= HANDOFF_WAYPOINT_MIN_DIST_M {
            wp
        } else {
            pick_handoff_point(g, me_pos, now)
        }
    } else {
        pick_handoff_point(g, me_pos, now)
    };

    let drop_blip = g.add_blip(BlipType::OBJECTIVE, drop_pos).ok();
    if let Some(b) = drop_blip {
        let _ = g.set_blip_style(b, BlipType::YELLOW, true);
        let _ = g.set_blip_name(b, "Ransom Drop");
    }
    let _ = g.set_waypoint(drop_pos);

    state.borrow_mut().handoff = Some(HandoffMission {
        drop_pos,
        drop_blip,
        phase: HandoffPhase::EnRoute,
        crew: Vec::new(),
        crew_blips: Vec::new(),
        ransom_payout,
        bonus_kind,
        bonus_value,
        archetype,
    });

    let dist = me_pos.distance(drop_pos) as u32;
    let _ = g.big_message(
        "RANSOM CALL",
        &format!("\"${ransom_payout} at the drop. Come alone.\" Drop-off {dist}m away: follow the yellow marker."),
        5.0,
    );
    let warn = if captive_dead {
        "Your captive is gone: expect a double-cross shootout at the drop."
    } else {
        "Bring the captive alive in your car. Show up without them and it turns into a shootout."
    };
    let _ = g.notify(warn);
    viper::log!("kidnap-ransom: ransom call, drop {dist}m away (${ransom_payout} + {})", bonus_kind.label());
    Ok(())
}

fn pick_handoff_point(g: &Game<'_>, from: Vec3, seed: u64) -> Vec3 {
    let h = mix64(seed ^ 0xA5A5_5A5A_1234_5678);
    let angle = ((h % 360) as f32) * (core::f32::consts::PI / 180.0);
    let dist = HANDOFF_MIN_DIST_M
        + (((h >> 16) % ((HANDOFF_MAX_DIST_M - HANDOFF_MIN_DIST_M) as u64 + 1)) as f32);
    let tx = from.x + approx_cos(angle) * dist;
    let ty = from.y + approx_sin(angle) * dist;
    let tz = resolve_ground_z(g, tx, ty, from.z);
    Vec3::new(tx, ty, tz)
}

/// Accept begging valuables from captive and release them, or cancel/clear active state.
fn action_accept_begging_or_release(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let mut st = state.borrow_mut();

    if let Some(mut cap) = st.captive.take() {
        clear_captive_blips(g, &mut cap);
        let ped = g.ped_from_handle(cap.handle).filter(is_ped_living);
        let was_alive = !matches!(cap.mode, CaptiveMode::Dead) && ped.is_some();
        if let Some(ped) = ped {
            let_captive_go(g, &ped, true);
        }
        if let Some(mut ho) = st.handoff.take() {
            cleanup_handoff(g, &mut ho, false);
        }
        if was_alive {
            let payout = cap.profile.beg_offer;
            let _ = me.give_cash(payout);
            st.total_earned = st.total_earned.saturating_add(payout as u64);
            let msg = format!(
                "Took their ${} in cash & valuables and let the {} go.",
                payout,
                cap.profile.archetype.label()
            );
            let _ = g.subtitle(&msg, 4500);
        } else {
            let _ = g.notify("Cleared the lost captive and the handoff.");
        }
        return Ok(());
    }

    if let Some(mut ho) = st.handoff.take() {
        cleanup_handoff(g, &mut ho, true);
        return g.notify("Cancelled active ransom handoff.");
    }

    if st.backseat.is_some() {
        cleanup_backseat(g, &mut st.backseat, true);
        return g.notify("Cancelled backseat ambush.");
    }

    g.notify("No captive or handoff to release.")
}

// -------------------------------------------------------------------------------------------------
// Periodic Tick Loop (500ms)
// -------------------------------------------------------------------------------------------------

fn on_tick(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<Flow> {
    let Ok(me) = g.player() else {
        return Ok(Flow::Continue);
    };
    let Ok(me_pos) = me.position() else {
        return Ok(Flow::Continue);
    };
    let now = g.now_ms();
    state.borrow_mut().last_player_pos = me_pos;

    if let Some(h) = tick_captive(g, &me, me_pos, now, state) {
        // The captive followed the player out of the car: held at gunpoint again.
        if let Some(ped) = g.ped_from_handle(h) {
            start_grab(g, state, &me, &ped);
            let key = state.borrow().keys.0.clone();
            let _ = g.subtitle(
                &format!("You pulled your captive out with you. Get back in (or press {key} at a car) to put them in the back."),
                4500,
            );
        }
    }
    tick_backseat(g, &me, me_pos, now, state);
    tick_handoff(g, &me, me_pos, now, state);

    Ok(Flow::Continue)
}

/// Returns the captive's handle when they are to be held at gunpoint again (they got out of the
/// car with the player).
fn tick_captive(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) -> Option<ScriptHandle> {
    let mut st = state.borrow_mut();
    let key = st.keys.0.clone();
    let cap = st.captive.as_mut()?;
    if matches!(cap.mode, CaptiveMode::Dead) {
        return None;
    }

    let Some(ped) = g.ped_from_handle(cap.handle) else {
        cap.mode = CaptiveMode::Dead;
        clear_captive_blips(g, cap);
        let _ = g.subtitle("Your captive is gone! A ransom handoff will now be a double-cross.", 4000);
        return None;
    };
    if !is_ped_living(&ped) {
        cap.mode = CaptiveMode::Dead;
        clear_captive_blips(g, cap);
        let _ = g.subtitle("Your captive died! Showing up to the drop will trigger an ambush.", 4500);
        return None;
    }

    match &mut cap.mode {
        // The every-frame grab loop handles it.
        CaptiveMode::Grabbed { .. } => {}
        CaptiveMode::Seated { vehicle } => match ped.vehicle().ok().flatten() {
            // Still in a car (the same one, or moved seats): leave them be. Never warped.
            Some(v) => {
                if let Ok(h) = v.handle() {
                    *vehicle = h;
                }
                // Moved over to the wheel with the player gone (not just stepping out next to the
                // car, when they follow them out): back to a back seat.
                let player_inside = me.vehicle().ok().flatten().is_some_and(|pv| pv.address() == v.address());
                let player_near = ped.position().map(|p| p.distance(me_pos)).unwrap_or(999.0) <= FOLLOW_OUT_RANGE_M;
                if !player_inside && !player_near && sits_in(&v, Seat::Driver, &ped) {
                    if let Some(seat) = back_seat(&v) {
                        let _ = ped.put_in_vehicle(&v, seat);
                        viper::log!("kidnap-ransom: captive had moved to the wheel; back to seat {}", seat.script_index());
                    }
                }
            }
            // Out of the car next to the player on foot: they came out with the player.
            None if me.vehicle().ok().flatten().is_none()
                && ped.position().map(|p| p.distance(me_pos)).unwrap_or(999.0) <= FOLLOW_OUT_RANGE_M =>
            {
                cap.mode = CaptiveMode::Grabbed { last_task_ms: now };
                viper::log!("kidnap-ransom: captive came out of the car with the player; held again");
                return Some(cap.handle);
            }
            // Out of the car on their own: they make a run for it (no warping back in).
            None => {
                let _ = ped.flee_from(&me.entity());
                cap.mode = CaptiveMode::Escaped { since_ms: now };
                let _ = g.subtitle(
                    &format!("Your captive got out and is running! Catch them: press {key} next to them."),
                    4500,
                );
                viper::log!("kidnap-ransom: seated captive left the car");
            }
        },
        CaptiveMode::Escaped { since_ms } => {
            let dist = ped.position().map(|p| p.distance(me_pos)).unwrap_or(999.0);
            if dist > ESCAPE_LOST_DIST_M || now.saturating_sub(*since_ms) > ESCAPE_LOST_MS {
                let _ = ped.set_can_ragdoll(true);
                cap.mode = CaptiveMode::Dead;
                clear_captive_blips(g, cap);
                let _ = g.subtitle("Your captive got away.", 4000);
            }
        }
        CaptiveMode::HeldAtSafehouse {
            anchor,
            held_since_ms,
            last_warn_heat,
            last_stars_triggered,
        } => {
            // Keep captive standing still at the anchor.
            if let Ok(p) = ped.position() {
                if p.distance(*anchor) > 3.5 {
                    let _ = ped.clear_tasks();
                    let _ = ped.teleport(*anchor);
                    let _ = ped.stand_still(None);
                }
            }

            let elapsed = now.saturating_sub(*held_since_ms);
            let prog = evaluate_safehouse_hold(cap.profile.base_ransom, cap.profile.archetype, elapsed);
            cap.current_ransom = prog.current_ransom;

            if prog.heat_pct >= 50 && *last_warn_heat < 50 {
                *last_warn_heat = 50;
                let _ = g.subtitle(
                    &format!(
                        "Safehouse ransom reached ${} — Police are starting to trace you (50% heat)!",
                        prog.current_ransom
                    ),
                    4500,
                );
            }

            if prog.target_wanted_stars > *last_stars_triggered {
                *last_stars_triggered = prog.target_wanted_stars;
                let cur_wanted = me.wanted_level().unwrap_or(0);
                if cur_wanted < prog.target_wanted_stars {
                    let _ = me.set_wanted_level(prog.target_wanted_stars);
                }
                let _ = g.subtitle(
                    &format!(
                        "Police traced your safehouse! ({}★ Wanted | Ransom: ${})",
                        prog.target_wanted_stars, prog.current_ransom
                    ),
                    5000,
                );
            }
        }
        CaptiveMode::Dead => {}
    }
    None
}

fn tick_backseat(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) {
    let phase = match state.borrow().backseat {
        Some(p) => p,
        None => return,
    };

    match phase {
        BackseatPhase::Hiding {
            vehicle,
            seat,
            started_ms,
            mut lured_driver,
            mut lured_ms,
            mut spawned_driver,
        } => {
            let Some(veh) = g.vehicle_from_handle(vehicle) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            if !keep_player_in_seat(me, &veh, seat) {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                let _ = g.notify("Left the car: backseat ambush ended.");
                return;
            }

            // Someone took the wheel: gun to their head, drive.
            if let Ok(Some(drv)) = veh.driver() {
                if drv.address() != me.address() {
                    if let Ok(drv_h) = drv.handle() {
                        let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
                        let leg_end = order_drive_leg(g, &drv, &veh, me_pos, dest);
                        state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                            vehicle,
                            seat,
                            driver: drv_h,
                            spawned_driver,
                            dest,
                            leg_end,
                            last_drive_cmd_ms: now,
                            arrived: false,
                        });
                        let _ = g.subtitle("Gun to the driver's head: \"Drive!\" Heading to your waypoint.", 4500);
                        return;
                    }
                }
            }

            // The lured owner didn't make it in: they get in now.
            if let Some(dh) = lured_driver {
                if now.saturating_sub(lured_ms) >= BACKSEAT_LURE_TIMEOUT_MS {
                    if let Some(drv) = g.ped_from_handle(dh).filter(is_ped_living) {
                        if veh.is_seat_free(Seat::Driver).unwrap_or(false) {
                            let _ = drv.clear_tasks();
                            let _ = drv.put_in_vehicle(&veh, Seat::Driver);
                        }
                    } else {
                        lured_driver = None;
                    }
                }
            }

            // After 4s with no driver, lure the nearest ambient human ped (or spawn one) to drive.
            if lured_driver.is_none() && now.saturating_sub(started_ms) >= BACKSEAT_LURE_DELAY_MS {
                let me_h = me.handle().ok();
                let sec_h = secondary_player_ped_handle(g);
                let veh_pos = veh.position().unwrap_or(me_pos);
                let mut chosen: Option<Ped<'_>> = None;
                let mut best_d = BACKSEAT_DRIVER_LURE_RANGE_M;

                for ped in g.peds_near(veh_pos, BACKSEAT_DRIVER_LURE_RANGE_M) {
                    let Ok(ph) = ped.handle() else { continue };
                    if Some(ph) == me_h || is_partner_ped(&ped, sec_h) {
                        continue;
                    }
                    if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
                        continue;
                    }
                    if ped.vehicle().ok().flatten().is_some() {
                        continue;
                    }
                    let d = ped.position().map(|p| p.distance(veh_pos)).unwrap_or(999.0);
                    if d < best_d {
                        best_d = d;
                        chosen = Some(ped);
                    }
                }

                if let Some(drv) = chosen {
                    let _ = drv.clear_tasks();
                    let _ = drv.enter_vehicle(&veh, Seat::Driver, Gait::Walk, Some(15_000));
                    lured_driver = drv.handle().ok();
                    let _ = g.subtitle("Someone is walking up to the car... Stay down!", 3500);
                } else {
                    let model = pick_human_spawn_model(g, veh_pos, 0);
                    let spawn_pos = Vec3::new(
                        veh_pos.x + 10.0,
                        veh_pos.y + 4.0,
                        resolve_ground_z(g, veh_pos.x + 10.0, veh_pos.y + 4.0, veh_pos.z),
                    );
                    if let Ok(drv) = g.spawn_ped(model, spawn_pos, 0.0) {
                        let _ = drv.enter_vehicle(&veh, Seat::Driver, Gait::Walk, Some(15_000));
                        lured_driver = drv.handle().ok();
                        spawned_driver = true;
                        let _ = g.subtitle("The car owner is coming... Stay hidden!", 3500);
                    }
                }
                lured_ms = now;
            }

            state.borrow_mut().backseat = Some(BackseatPhase::Hiding {
                vehicle,
                seat,
                started_ms,
                lured_driver,
                lured_ms,
                spawned_driver,
            });
        }
        BackseatPhase::HoldingDriver {
            vehicle,
            seat,
            driver,
            spawned_driver,
            dest,
            leg_end,
            last_drive_cmd_ms,
            arrived,
        } => {
            let Some(veh) = g.vehicle_from_handle(vehicle) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            if !keep_player_in_seat(me, &veh, seat) {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, false);
                let _ = g.notify("Left the car: backseat ambush ended.");
                return;
            }
            let Some(drv) = g.ped_from_handle(driver) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            if !is_ped_living(&drv) {
                state.borrow_mut().backseat = None;
                let _ = g.notify("Driver died — backseat ambush ended.");
                return;
            }
            if arrived {
                return;
            }

            if me_pos.distance(dest) <= BACKSEAT_ARRIVAL_RADIUS_M {
                let _ = drv.clear_tasks();
                let mut st = state.borrow_mut();
                st.backseat = Some(BackseatPhase::HoldingDriver {
                    vehicle,
                    seat,
                    driver,
                    spawned_driver,
                    dest,
                    leg_end,
                    last_drive_cmd_ms,
                    arrived: true,
                });
                let msg = format!(
                    "Arrived! {}: take the driver hostage, {}: new waypoint, or get out.",
                    st.keys.0, st.keys.1
                );
                let _ = g.subtitle(&msg, 5000);
                return;
            }

            // Next leg when this one is nearly done, and re-order now and then (traffic).
            // The drive task restarts when given again, so only on a new leg, or when the car has
            // been standing for a while (traffic, a dropped task).
            let leg_done = me_pos.distance(leg_end) <= DRIVE_LEG_REORDER_M && leg_end != dest;
            let moving = veh.speed().unwrap_or(0.0) > 1.0;
            if moving {
                if let Some(BackseatPhase::HoldingDriver { last_drive_cmd_ms, .. }) = state.borrow_mut().backseat.as_mut() {
                    *last_drive_cmd_ms = now;
                }
            }
            if leg_done || (!moving && now.saturating_sub(last_drive_cmd_ms) >= DRIVE_STALL_MS) {
                let leg_end = order_drive_leg(g, &drv, &veh, me_pos, dest);
                state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                    vehicle,
                    seat,
                    driver,
                    spawned_driver,
                    dest,
                    leg_end,
                    last_drive_cmd_ms: now,
                    arrived: false,
                });
            }
        }
    }
}

fn tick_handoff(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) {
    let mut st = state.borrow_mut();
    let ModState {
        config,
        captive,
        handoff,
        total_ransoms_collected,
        total_earned,
        ..
    } = &mut *st;
    let Some(ho) = handoff.as_mut() else {
        return;
    };

    let mut clear_handoff = false;

    match ho.phase {
        HandoffPhase::EnRoute => {
            if me_pos.distance(ho.drop_pos) <= HANDOFF_SPAWN_RADIUS_M {
                spawn_handoff_crew(g, ho);
                if !ho.crew.is_empty() {
                    ho.phase = HandoffPhase::CrewSpawned;
                    let _ = g.subtitle(
                        "Ransom contact spotted ahead! Approach the yellow marker to make the exchange.",
                        4000,
                    );
                }
            }
        }
        HandoffPhase::CrewSpawned => {
            if me_pos.distance(ho.drop_pos) <= HANDOFF_TRIGGER_RADIUS_M {
                // Determine if captive is alive and present near the drop.
                let (captive_alive, captive_present) = match captive.as_ref() {
                    Some(cap) if !matches!(cap.mode, CaptiveMode::Dead) => {
                        match g.ped_from_handle(cap.handle) {
                            Some(p) if is_ped_living(&p) => {
                                let present = p
                                    .position()
                                    .ok()
                                    .is_some_and(|cp| cp.distance(ho.drop_pos) <= HANDOFF_CAPTIVE_PRESENT_RADIUS_M);
                                (true, present)
                            }
                            _ => (false, false),
                        }
                    }
                    _ => (false, false),
                };

                let roll = (mix64(now ^ 0xDEAD_BEEF_CAFE_BABE) % 100) as u8;
                let outcome = evaluate_handoff_outcome(
                    captive_alive,
                    captive_present,
                    ho.archetype,
                    config.ambush_risk,
                    roll,
                );

                match outcome {
                    HandoffOutcome::PeacefulExchange => {
                        let total = ho.ransom_payout.saturating_add(ho.bonus_value);
                        let _ = me.give_cash(total);
                        *total_ransoms_collected = total_ransoms_collected.saturating_add(1);
                        *total_earned = total_earned.saturating_add(total as u64);

                        // Hand the captive over: out of the car, they walk off.
                        if let Some(mut cap) = captive.take() {
                            clear_captive_blips(g, &mut cap);
                            if let Some(p) = g.ped_from_handle(cap.handle) {
                                let_captive_go(g, &p, false);
                            }
                        }
                        if let Some(b) = ho.drop_blip.take() {
                            let _ = g.remove_blip(b);
                        }
                        let _ = g.clear_waypoint();

                        let title = "RANSOM COLLECTED";
                        let sub = format!(
                            "Received ${} + {} (${}) — clean handoff!",
                            ho.ransom_payout,
                            ho.bonus_kind.label(),
                            ho.bonus_value
                        );
                        let _ = g.big_message(title, &sub, 5.0);
                        viper::log!("kidnap-ransom: {}", sub);
                        ho.phase = HandoffPhase::PeacefulComplete { completed_ms: now };
                    }
                    HandoffOutcome::AmbushedWithCaptive
                    | HandoffOutcome::DoubleCrossAmbushNoCaptive
                    | HandoffOutcome::DoubleCrossAmbushCaptiveDead => {
                        // Turn contact & guards hostile and mark them with red blips!
                        for &h in &ho.crew {
                            if let Some(p) = g.ped_from_handle(h) {
                                let _ = p.set_relationship_group(HATES_PLAYER_GROUP);
                                let _ = p.clear_tasks();
                                let _ = p.fight(me);
                                if let Ok(b) = g.add_blip_on_ped(BlipType::LOCATION, &p) {
                                    let _ = g.set_blip_style(b, BlipType::RED, true);
                                    let _ = g.set_blip_name(b, "Ambush Hostile");
                                    ho.crew_blips.push(b);
                                }
                            }
                        }
                        if let Some(b) = ho.drop_blip.take() {
                            let _ = g.remove_blip(b);
                        }
                        let msg = match outcome {
                            HandoffOutcome::DoubleCrossAmbushCaptiveDead => {
                                "They found out the captive is gone! Clear the ambush crew to take the ransom stash!"
                            }
                            HandoffOutcome::DoubleCrossAmbushNoCaptive => {
                                "No hostage! They know it's a double-cross — take them out to loot the ransom!"
                            }
                            _ => match ho.archetype {
                                NpcArchetype::WealthyVip => {
                                    "Trap! The VIP's armed bodyguards are ambushing you — clear them to take the cash & jewelry!"
                                }
                                NpcArchetype::CartelTrafficker => {
                                    "Cartel ambush! Wipe out the crew to seize the ransom & drug bag!"
                                }
                                NpcArchetype::Civilian => {
                                    "Ambush! Take out the contact's crew to claim the ransom!"
                                }
                            },
                        };
                        let _ = g.big_message("AMBUSH!", msg, 5.0);
                        viper::log!("kidnap-ransom: ambush triggered ({:?})", outcome);
                        ho.phase = HandoffPhase::AmbushActive;
                    }
                }
            }
        }
        HandoffPhase::AmbushActive => {
            let mut alive_count = 0usize;
            for &h in &ho.crew {
                if let Some(p) = g.ped_from_handle(h) {
                    if is_ped_living(&p) {
                        alive_count += 1;
                    }
                }
            }
            if alive_count == 0 {
                let total = ho.ransom_payout.saturating_add(ho.bonus_value);
                let _ = me.give_cash(total);
                *total_ransoms_collected = total_ransoms_collected.saturating_add(1);
                *total_earned = total_earned.saturating_add(total as u64);

                let sub = format!(
                    "Seized ${} + {} (${}) from the ambush crew!",
                    ho.ransom_payout,
                    ho.bonus_kind.label(),
                    ho.bonus_value
                );
                let _ = g.big_message("AMBUSH CLEARED", &sub, 5.0);
                viper::log!("kidnap-ransom: {}", sub);

                if let Some(mut cap) = captive.take() {
                    clear_captive_blips(g, &mut cap);
                    if let Some(p) = g.ped_from_handle(cap.handle) {
                        let_captive_go(g, &p, true);
                    }
                }
                let _ = g.clear_waypoint();
                clear_handoff = true;
            }
        }
        HandoffPhase::PeacefulComplete { completed_ms } => {
            if now.saturating_sub(completed_ms) >= HANDOFF_PEACEFUL_CLEANUP_MS {
                clear_handoff = true;
            }
        }
    }

    if clear_handoff {
        if let Some(mut done_ho) = handoff.take() {
            cleanup_handoff(g, &mut done_ho, false);
        }
    }
}

fn spawn_handoff_crew(g: &Game<'_>, ho: &mut HandoffMission) {
    let total_members = 1 + ho.archetype.handoff_guard_count();
    let offsets: [(f32, f32); 4] = [(0.0, 0.0), (2.4, -1.2), (-2.4, -1.2), (0.0, -2.6)];

    for (i, &(ox, oy)) in offsets.iter().enumerate().take(total_members) {
        let x = ho.drop_pos.x + ox;
        let y = ho.drop_pos.y + oy;
        let z = resolve_ground_z(g, x, y, ho.drop_pos.z);
        let model = pick_human_spawn_model(g, ho.drop_pos, i);
        if let Ok(ped) = g.spawn_ped(model, Vec3::new(x, y, z), 0.0) {
            if let Some(w) = pick_guard_weapon(g, ho.archetype, i) {
                let _ = g.give_weapon(&ped, w, GUARD_AMMO);
            }
            let _ = ped.stand_still(None);
            if let Ok(h) = ped.handle() {
                ho.crew.push(h);
            }
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Test hook
// -------------------------------------------------------------------------------------------------

/// One line about where things stand, for the log (test hook `dump`).
fn dump_state(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    let st = state.borrow();
    let me = g.player().ok();
    let me_veh = me.as_ref().and_then(|m| m.vehicle().ok().flatten());
    let me_seat = match (&me, &me_veh) {
        (Some(m), Some(v)) => {
            let seats = v.passenger_seats().unwrap_or(0).min(14) as u8;
            core::iter::once(Seat::Driver)
                .chain((0..seats).map(Seat::Passenger))
                .find(|s| sits_in(v, *s, m))
                .map_or(-9, |s| s.script_index())
        }
        _ => -9,
    };
    let cap = st.captive.as_ref().map(|c| {
        let ped = g.ped_from_handle(c.handle);
        let veh = ped.as_ref().and_then(|p| p.vehicle().ok().flatten());
        let seat = match (&ped, &veh) {
            (Some(p), Some(v)) => {
                let seats = v.passenger_seats().unwrap_or(0).min(14) as u8;
                core::iter::once(Seat::Driver)
                    .chain((0..seats).map(Seat::Passenger))
                    .find(|s| sits_in(v, *s, p))
                    .map_or(-9, |s| s.script_index())
            }
            _ => -9,
        };
        let same_car = matches!((&veh, &me_veh), (Some(a), Some(b)) if a.address() == b.address());
        let dist = match (&ped, &me) {
            (Some(p), Some(m)) => match (p.position(), m.position()) {
                (Ok(a), Ok(b)) => a.distance(b),
                _ => -1.0,
            },
            _ => -1.0,
        };
        format!(
            "mode={:?} alive={} in_car={} seat={} same_car_as_player={} dist={:.1}",
            c.mode,
            ped.as_ref().is_some_and(is_ped_living),
            veh.is_some(),
            seat,
            same_car,
            dist
        )
    });
    viper::log!(
        "kidnap-ransom: dump step={:?} player_in_car={} player_seat={} captive=[{}] backseat={:?} handoff={:?}",
        kidnap_step(&st),
        me_veh.is_some(),
        me_seat,
        cap.unwrap_or_default(),
        st.backseat,
        st.handoff.as_ref().map(|h| (h.phase, h.drop_pos))
    );
}

/// Off-by-default test hook (`[mod] quick_test_input = true`): each tick reads and deletes
/// `mods\viper_kidnap_ransom.quicktest` and runs its lines through the same functions the keys and
/// the menu call: `kidnap`, `backseat`, `ransom`, `hold`, `release`, `dump`, `doors`, `wp <x> <y>`.
#[cfg(not(test))]
fn run_quick_test(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    let dir = sys::exe_dir();
    if dir.is_empty() {
        return;
    }
    let path = sys::WidePath::join(&[&dir], "mods\\viper_kidnap_ransom.quicktest");
    let Some(bytes) = sys::read_file(&path, 4096) else { return };
    let _ = sys::delete_file(&path);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        viper::log!("kidnap-ransom: quicktest {line}");
        let mut w = line.split_whitespace();
        let r = match (w.next(), w.next(), w.next()) {
            (Some("kidnap"), _, _) => action_kidnap_key(g, state),
            (Some("backseat"), _, _) => action_backseat_ambush(g, state),
            (Some("ransom"), _, _) => action_demand_ransom(g, state),
            (Some("hold"), _, _) => action_hold_at_safehouse(g, state),
            (Some("release"), _, _) => action_accept_begging_or_release(g, state),
            (Some("dump"), _, _) => {
                dump_state(g, state);
                Ok(())
            }
            (Some("doors"), _, _) => {
                let at = g.player().and_then(|p| p.position()).unwrap_or_default();
                for v in g.vehicles() {
                    let Ok(p) = v.position() else { continue };
                    if p.distance(at) <= 60.0 {
                        viper::log!(
                            "kidnap-ransom: car {:#x} model {:#x} doors={:?} passenger_seats={:?} back_seat={:?}",
                            v.address(),
                            v.model().map(|m| m.hash()).unwrap_or(0),
                            v.door_count(),
                            v.passenger_seats(),
                            back_seat(&v)
                        );
                    }
                }
                Ok(())
            }
            (Some("wp"), Some(x), Some(y)) => match (x.parse::<f32>(), y.parse::<f32>()) {
                (Ok(x), Ok(y)) => g.set_waypoint(Vec3::new(x, y, 0.0)),
                _ => Ok(()),
            },
            _ => {
                viper::log!("kidnap-ransom: quicktest: unknown line");
                Ok(())
            }
        };
        if let Err(e) = r {
            viper::log!("kidnap-ransom: quicktest {line}: {e:?}");
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Mod Menu
// -------------------------------------------------------------------------------------------------

struct KidnapMenu {
    state: Rc<RefCell<ModState>>,
    last_refresh_ms: u64,
}

impl KidnapMenu {
    fn new(state: Rc<RefCell<ModState>>) -> Self {
        Self {
            state,
            last_refresh_ms: 0,
        }
    }

    fn build_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let status_label = if let Some(ho) = &st.handoff {
            match ho.phase {
                HandoffPhase::EnRoute | HandoffPhase::CrewSpawned => {
                    let dist = st.last_player_pos.distance(ho.drop_pos) as u32;
                    format!("Ransom Drop: {}m (${})", dist, ho.ransom_payout)
                }
                HandoffPhase::AmbushActive => format!(
                    "Ambush! (${} + {})",
                    ho.ransom_payout,
                    ho.bonus_kind.label()
                ),
                HandoffPhase::PeacefulComplete { .. } => String::from("Ransom Collected!"),
            }
        } else if let Some(cap) = &st.captive {
            let who = cap.profile.archetype.label();
            match cap.mode {
                CaptiveMode::Grabbed { .. } => format!("Grabbed: {} (${})", who, cap.current_ransom),
                CaptiveMode::Seated { .. } => format!("In the Car: {} (${})", who, cap.current_ransom),
                CaptiveMode::Escaped { .. } => format!("Escaping: {}", who),
                CaptiveMode::HeldAtSafehouse {
                    last_warn_heat,
                    last_stars_triggered,
                    ..
                } => {
                    let heat_tag = if last_stars_triggered > 0 {
                        format!("{}★ Heat!", last_stars_triggered)
                    } else if last_warn_heat >= 50 {
                        String::from("Tracing...")
                    } else {
                        String::from("Growing")
                    };
                    format!("Holding: {} (${} | {})", who, cap.current_ransom, heat_tag)
                }
                CaptiveMode::Dead => format!("Captive Gone: {}", who),
            }
        } else if let Some(bs) = st.backseat {
            match bs {
                BackseatPhase::Hiding { .. } => String::from("Backseat: Hiding"),
                BackseatPhase::HoldingDriver { arrived: false, .. } => String::from("Backseat: Driver at Gunpoint"),
                BackseatPhase::HoldingDriver { arrived: true, .. } => String::from("Backseat: Arrived"),
            }
        } else {
            format!(
                "No Captive (Collected: {} | ${})",
                st.total_ransoms_collected, st.total_earned
            )
        };

        let hold_label = match &st.captive {
            Some(cap) if matches!(cap.mode, CaptiveMode::HeldAtSafehouse { .. }) => "Take Captive from Safehouse",
            _ => "Hold Captive Here (Safehouse)",
        };

        vec![
            Row::action(status_label).description(next_step_hint(&st)),
            Row::action(format!("{} ({})", kidnap_step(&st).label(), st.keys.0))
                .description("One key for the whole job: grab someone at gunpoint, shove them into a car, then call for the ransom."),
            Row::action(format!("Backseat Ambush ({})", st.keys.1))
                .description("Next to a parked 4-door car: hide in the back seat. The owner drives you to your waypoint at gunpoint."),
            Row::action("Call for Ransom (Drop-off Point)")
                .description("The family names a drop-off point: yellow marker and GPS. Your map waypoint is used if it is 60m+ away."),
            Row::action(hold_label)
                .description("Keep the captive where you stand: the ransom grows each minute, and so does police heat."),
            Row::action("Accept Begging / Release Captive")
                .description("Take their pocket cash and let them go, or cancel the handoff / backseat ambush."),
            Row::toggle("Crowd Witness Heat", st.config.crowd_witness_heat)
                .description("Witnesses run, and three or more call the cops (1 star)."),
            Row::action("Ambush Risk")
                .detail(st.config.ambush_risk.label())
                .description("How often the ransom drop turns into a shootout."),
        ]
    }
}

impl MenuHandler for KidnapMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        load_config(g, &self.state);
        self.last_refresh_ms = g.now_ms();
        Ok(Page::new(PAGE_MAIN, String::from("Kidnap & Ransom"), self.build_rows()))
    }

    fn event(&mut self, g: &Game<'_>, m: &mut Menu, event: Event) -> Result<()> {
        let Event::Selected {
            page: PAGE_MAIN,
            row,
        } = event
        else {
            return Ok(());
        };

        match row {
            ROW_STATUS => {}
            ROW_KIDNAP => {
                action_kidnap_key(g, &self.state)?;
            }
            ROW_BACKSEAT => {
                action_backseat_ambush(g, &self.state)?;
            }
            ROW_DEMAND_RANSOM => {
                action_demand_ransom(g, &self.state)?;
            }
            ROW_HOLD_SAFEHOUSE => {
                action_hold_at_safehouse(g, &self.state)?;
            }
            ROW_ACCEPT_OR_RELEASE => {
                action_accept_begging_or_release(g, &self.state)?;
            }
            ROW_CROWD_HEAT => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.crowd_witness_heat = !st.config.crowd_witness_heat;
                    st.config
                };
                save_config(g, cfg);
            }
            ROW_AMBUSH_RISK => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.ambush_risk = st.config.ambush_risk.cycle();
                    st.config
                };
                save_config(g, cfg);
            }
            _ => {}
        }

        if let Some(p) = m.page_mut() {
            p.set_rows(self.build_rows());
        }
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, m: &mut Menu) {
        let now = g.now_ms();
        if now.saturating_sub(self.last_refresh_ms) >= MENU_REFRESH_MS {
            self.last_refresh_ms = now;
            if let Some(p) = m.page_mut() {
                p.set_rows(self.build_rows());
            }
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Registration & Lifecycle
// -------------------------------------------------------------------------------------------------

#[cfg(not(test))]
fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(ModState::default()));
    let quick_test = m.setting_bool("quick_test_input").unwrap_or(false);

    m.mod_menu(KidnapMenu::new(Rc::clone(&state)));

    // The one-time move off the old Alt+T / Alt+B defaults runs before the keys are bound, so a
    // moved key works from this start on.
    let keys = hotkeys::load_and_migrate();
    {
        let label = |a: &str, d: &str| hotkeys::key_label(hotkeys::key_now(m, keys.as_ref(), a), d);
        state.borrow_mut().keys =
            (label("kidnap_npc", DEFAULT_KEY_KIDNAP_NPC), label("backseat_ambush", DEFAULT_KEY_BACKSEAT_AMBUSH));
    }

    {
        let st = Rc::clone(&state);
        hotkeys::action_now(m, keys.as_ref(), "kidnap_npc", Chord::new(Key::D5), move |g| {
            action_kidnap_key(g, &st)
        });
    }

    {
        let st = Rc::clone(&state);
        hotkeys::action_now(m, keys.as_ref(), "backseat_ambush", Chord::new(Key::D6), move |g| {
            action_backseat_ambush(g, &st)
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_start(move |g| {
            ensure_launcher_keybindings_seeded();
            load_config(g, &st);
            let tick_st = Rc::clone(&st);
            let id = g.every(TICK_INTERVAL_MS, move |g| {
                if quick_test {
                    run_quick_test(g, &tick_st);
                }
                on_tick(g, &tick_st)
            });
            st.borrow_mut().tick_task = Some(id);
            viper::log!("kidnap-ransom v{MOD_VERSION} started");
            Ok(())
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_unload(move |g| {
            if let Some(id) = st.borrow_mut().tick_task.take() {
                g.cancel(id);
            }
            cleanup_all(g, &st, true);
            viper::log!("kidnap-ransom v{MOD_VERSION} unloaded cleanly");
            Ok(())
        });
    }
}

// -------------------------------------------------------------------------------------------------
// Host Unit Tests (`cargo test --lib --target aarch64-apple-darwin`)
// -------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_archetype_classification_and_ransom_ranges() {
        let mut saw_vip = false;
        let mut saw_cartel = false;
        let mut saw_civ = false;

        for i in 0..200u64 {
            let model = 0x1000_0000_0000_0000u64.wrapping_add(i.wrapping_mul(0x1337_BEEF));
            let prof = classify_npc(model, i % 3 == 0, i % 5 == 0);
            match prof.archetype {
                NpcArchetype::WealthyVip => {
                    saw_vip = true;
                    assert!(
                        (8_000..=25_000).contains(&prof.base_ransom),
                        "VIP ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::JewelryBag);
                    assert!((2_500..=6_000).contains(&prof.bonus_value));
                }
                NpcArchetype::CartelTrafficker => {
                    saw_cartel = true;
                    assert!(
                        (5_000..=16_000).contains(&prof.base_ransom),
                        "Cartel ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::DrugBag);
                    assert!((2_000..=5_000).contains(&prof.bonus_value));
                }
                NpcArchetype::Civilian => {
                    saw_civ = true;
                    assert!(
                        (350..=2_200).contains(&prof.base_ransom),
                        "Civilian ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::PersonalValuables);
                    assert!((120..=750).contains(&prof.beg_offer));
                }
            }
        }
        assert!(saw_vip && saw_cartel && saw_civ, "must classify all 3 archetypes");

        // Determinism check: same inputs always produce identical profile.
        let a = classify_npc(0xABCD_EF01_2345_6789, true, false);
        let b = classify_npc(0xABCD_EF01_2345_6789, true, false);
        assert_eq!(a, b);
    }

    #[test]
    fn armed_and_leo_resistance_gating() {
        let cop_model = LEO_SECURITY_MODEL_HASHES[0];
        let civ_model = 0x1111_2222_3333_4444;

        assert_eq!(
            evaluate_target_resistance(false, cop_model, false),
            ResistanceOutcome::FightsBackLeo
        );
        assert_eq!(
            evaluate_target_resistance(true, civ_model, false),
            ResistanceOutcome::FightsBackArmed
        );
        assert_eq!(
            evaluate_target_resistance(false, civ_model, true),
            ResistanceOutcome::FightsBackArmed
        );
        assert_eq!(
            evaluate_target_resistance(false, civ_model, false),
            ResistanceOutcome::Complies
        );
    }

    #[test]
    fn crowd_witness_heat_gating() {
        // Disabled -> never panics or raises wanted level
        let off = evaluate_crowd_witness_heat(10, false, 0);
        assert!(!off.witnesses_panic);
        assert_eq!(off.raise_wanted_to, None);

        // 1-2 witnesses -> panic/flee, no wanted star yet
        let few = evaluate_crowd_witness_heat(2, true, 0);
        assert!(few.witnesses_panic);
        assert_eq!(few.raise_wanted_to, None);

        // >= 3 witnesses with 0 wanted -> panic + 1 star wanted
        let crowd = evaluate_crowd_witness_heat(3, true, 0);
        assert!(crowd.witnesses_panic);
        assert_eq!(crowd.raise_wanted_to, Some(1));

        // Already wanted -> don't downgrade or re-trigger
        let already = evaluate_crowd_witness_heat(6, true, 2);
        assert!(already.witnesses_panic);
        assert_eq!(already.raise_wanted_to, None);
    }

    #[test]
    fn safehouse_ransom_growth_and_heat_escalation() {
        // Wealthy VIP: base $10,000 -> cap $25,000 (2.5x), +$1,500/min, +25% heat/min
        let t0 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 0);
        assert_eq!(t0.current_ransom, 10_000);
        assert_eq!(t0.max_ransom, 25_000);
        assert_eq!(t0.heat_pct, 0);
        assert_eq!(t0.target_wanted_stars, 0);

        // After 4 minutes: +$6,000 ($16,000), heat = 100% -> 1 star
        let t4 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 4 * MS_PER_MINUTE);
        assert_eq!(t4.current_ransom, 16_000);
        assert_eq!(t4.heat_pct, 100);
        assert_eq!(t4.target_wanted_stars, 1);

        // After 6 minutes: +$9,000 ($19,000), heat = 150% -> 2 stars
        let t6 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 6 * MS_PER_MINUTE);
        assert_eq!(t6.current_ransom, 19_000);
        assert_eq!(t6.heat_pct, 150);
        assert_eq!(t6.target_wanted_stars, 2);

        // After 20 minutes: capped at 2.5x ($25,000), heat capped at 250% -> 3 stars
        let t20 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 20 * MS_PER_MINUTE);
        assert_eq!(t20.current_ransom, 25_000);
        assert_eq!(t20.target_wanted_stars, 3);

        // Civilian: base $1,000 -> cap $2,500, +$500/min, +15% heat/min
        let civ2 = evaluate_safehouse_hold(1_000, NpcArchetype::Civilian, 2 * MS_PER_MINUTE);
        assert_eq!(civ2.current_ransom, 2_000);
        assert_eq!(civ2.heat_pct, 30);
        assert_eq!(civ2.target_wanted_stars, 0);
    }

    #[test]
    fn handoff_outcome_matrix() {
        // Captive dead -> ALWAYS DoubleCrossAmbushCaptiveDead (even with AmbushRisk::Off & roll 99)
        assert_eq!(
            evaluate_handoff_outcome(false, false, NpcArchetype::Civilian, AmbushRisk::Off, 99),
            HandoffOutcome::DoubleCrossAmbushCaptiveDead
        );
        assert!(evaluate_handoff_outcome(false, true, NpcArchetype::WealthyVip, AmbushRisk::Off, 99).is_ambush());

        // Captive alive but NOT present -> ALWAYS DoubleCrossAmbushNoCaptive
        assert_eq!(
            evaluate_handoff_outcome(true, false, NpcArchetype::Civilian, AmbushRisk::Off, 99),
            HandoffOutcome::DoubleCrossAmbushNoCaptive
        );

        // Captive alive & present with AmbushRisk::Off -> ALWAYS PeacefulExchange
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Off, 0),
            HandoffOutcome::PeacefulExchange
        );

        // Captive alive & present with AmbushRisk::Normal:
        // Cartel chance = 45%: roll 44 -> ambush, roll 45 -> peaceful
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Normal, 44),
            HandoffOutcome::AmbushedWithCaptive
        );
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Normal, 45),
            HandoffOutcome::PeacefulExchange
        );

        // Wealthy VIP on High = 60%: roll 59 -> ambush, roll 60 -> peaceful
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::WealthyVip, AmbushRisk::High, 59),
            HandoffOutcome::AmbushedWithCaptive
        );
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::WealthyVip, AmbushRisk::High, 60),
            HandoffOutcome::PeacefulExchange
        );
    }

    #[test]
    fn toml_keybind_seeding_preserves_user_rebinds() {
        // Fresh empty file seeds both defaults.
        let seeded = seed_missing_keybindings_toml("").expect("should seed empty toml");
        let (cfg, _) = Config::parse(&seeded);
        assert_eq!(cfg.get("keys.kidnap_npc"), Some(DEFAULT_KEY_KIDNAP_NPC));
        assert_eq!(cfg.get("keys.backseat_ambush"), Some(DEFAULT_KEY_BACKSEAT_AMBUSH));

        // Second pass is a no-op.
        assert_eq!(seed_missing_keybindings_toml(&seeded), None);

        // Existing user rebind is never overwritten, while missing key is added.
        let partial = "[keys]\nkidnap_npc = \"Ctrl+K\"\n[mod]\ncustom = \"yes\"\n";
        let updated = seed_missing_keybindings_toml(partial).expect("should add missing backseat_ambush");
        let (cfg2, _) = Config::parse(&updated);
        assert_eq!(cfg2.get("keys.kidnap_npc"), Some("Ctrl+K"));
        assert_eq!(cfg2.get("keys.backseat_ambush"), Some(DEFAULT_KEY_BACKSEAT_AMBUSH));
        assert_eq!(cfg2.get("mod.custom"), Some("yes"));
    }

    #[test]
    fn captive_goes_in_the_back_and_front_only_with_a_driver() {
        // Sedan (3 passenger seats), all free, nobody at the wheel: rear-left.
        assert_eq!(pick_captive_seat(3, |_| true, false), Some(1));
        // Rear-left taken: rear-right.
        assert_eq!(pick_captive_seat(3, |i| i != 1, false), Some(2));
        // Both rear seats taken, wheel empty: never the front seat (the game would move them to the wheel).
        assert_eq!(pick_captive_seat(3, |i| i == 0, false), None);
        // ...but with someone driving, the front seat is fine.
        assert_eq!(pick_captive_seat(3, |i| i == 0, true), Some(0));
        // Two-seater: only with a driver.
        assert_eq!(pick_captive_seat(1, |_| true, false), None);
        assert_eq!(pick_captive_seat(1, |_| true, true), Some(0));
        assert_eq!(pick_captive_seat(0, |_| true, true), None);
    }

    #[test]
    fn backseat_ambush_never_uses_the_front_seat() {
        assert_eq!(pick_back_seat(3, |_| true), Some(1));
        assert_eq!(pick_back_seat(3, |i| i == 2), Some(2));
        assert_eq!(pick_back_seat(3, |i| i == 0), None);
        // Two-door car: no back seat at all.
        assert_eq!(pick_back_seat(1, |_| true), None);
    }

    #[test]
    fn long_drives_go_in_legs() {
        let from = Vec3::new(0.0, 0.0, 0.0);
        // Close destination: straight there.
        assert_eq!(next_leg_xy(from, Vec3::new(100.0, 50.0, 0.0)), (100.0, 50.0));
        // Far destination: 150m along the line.
        let (x, y) = next_leg_xy(from, Vec3::new(900.0, 0.0, 0.0));
        assert!((x - DRIVE_LEG_M).abs() < 0.5 && y.abs() < 0.01, "{x} {y}");
        let (x, y) = next_leg_xy(from, Vec3::new(0.0, -600.0, 0.0));
        assert!(x.abs() < 0.01 && (y + DRIVE_LEG_M).abs() < 0.5, "{x} {y}");
    }

    #[test]
    fn held_captive_is_ahead_of_the_player() {
        // Heading 0 = north (+y).
        let p = ahead_of(Vec3::new(10.0, 10.0, 5.0), 0.0, 1.0);
        assert!((p.x - 10.0).abs() < 0.01 && (p.y - 11.0).abs() < 0.01 && p.z == 5.0);
        // Heading +90 degrees = west (-x).
        let p = ahead_of(Vec3::ZERO, core::f32::consts::FRAC_PI_2, 2.0);
        assert!((p.x + 2.0).abs() < 0.02 && p.y.abs() < 0.02, "{p:?}");
    }
}
