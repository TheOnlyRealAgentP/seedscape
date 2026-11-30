//! Biome properties per version (port of cubiomes biomes.c).
use crate::ids::*;

pub fn biome_exists(mc: i32, id: i32) -> bool {
    if mc >= MC_1_18 {
        if (soul_sand_valley..=basalt_deltas).contains(&id) { return true; }
        if (small_end_islands..=end_barrens).contains(&id) { return true; }
        if id == pale_garden { return mc >= MC_1_21_WD; }
        if id == cherry_grove { return mc >= MC_1_20; }
        if id == deep_dark || id == mangrove_swamp { return mc >= MC_1_19_2; }
        return matches!(id,
            ocean | plains | desert | mountains | forest | taiga | swamp | river | nether_wastes | the_end | frozen_ocean |
            frozen_river | snowy_tundra | mushroom_fields | beach | jungle | jungle_edge | deep_ocean | stone_shore | snowy_beach |
            birch_forest | dark_forest | snowy_taiga | giant_tree_taiga | wooded_mountains | savanna | savanna_plateau | badlands |
            wooded_badlands_plateau | warm_ocean | lukewarm_ocean | cold_ocean | deep_warm_ocean | deep_lukewarm_ocean |
            deep_cold_ocean | deep_frozen_ocean | sunflower_plains | gravelly_mountains | flower_forest | ice_spikes |
            tall_birch_forest | giant_spruce_taiga | shattered_savanna | eroded_badlands | bamboo_jungle | dripstone_caves |
            lush_caves | meadow | grove | snowy_slopes | stony_peaks | jagged_peaks | frozen_peaks);
    }
    if mc <= MC_B1_7 {
        return matches!(id, plains | desert | forest | taiga | swamp | snowy_tundra | savanna | seasonal_forest | rainforest | shrubland | ocean | frozen_ocean);
    }
    if mc <= MC_B1_8 && matches!(id, frozen_ocean | frozen_river | snowy_tundra | mushroom_fields | mushroom_field_shore | the_end) {
        return false;
    }
    if mc <= MC_1_0 && matches!(id, snowy_mountains | beach | desert_hills | wooded_hills | taiga_hills | mountain_edge) {
        return false;
    }
    if (ocean..=mountain_edge).contains(&id) { return true; }
    if (jungle..=jungle_hills).contains(&id) { return mc >= MC_1_2; }
    if (jungle_edge..=badlands_plateau).contains(&id) { return mc >= MC_1_7; }
    if (small_end_islands..=end_barrens).contains(&id) { return mc >= MC_1_9; }
    if (warm_ocean..=deep_frozen_ocean).contains(&id) { return mc >= MC_1_13; }
    match id {
        the_void => mc >= MC_1_9,
        sunflower_plains | desert_lakes | gravelly_mountains | flower_forest | taiga_mountains | swamp_hills | ice_spikes |
        modified_jungle | modified_jungle_edge | tall_birch_forest | tall_birch_hills | dark_forest_hills | snowy_taiga_mountains |
        giant_spruce_taiga | giant_spruce_taiga_hills | modified_gravelly_mountains | shattered_savanna | shattered_savanna_plateau |
        eroded_badlands | modified_wooded_badlands_plateau | modified_badlands_plateau => mc >= MC_1_7,
        bamboo_jungle | bamboo_jungle_hills => mc >= MC_1_14,
        soul_sand_valley | crimson_forest | warped_forest | basalt_deltas => mc >= MC_1_16_1,
        dripstone_caves | lush_caves => mc >= MC_1_17,
        _ => false,
    }
}

pub fn is_overworld(mc: i32, id: i32) -> bool {
    if !biome_exists(mc, id) { return false; }
    if (small_end_islands..=end_barrens).contains(&id) { return false; }
    if (soul_sand_valley..=basalt_deltas).contains(&id) { return false; }
    match id {
        nether_wastes | the_end => false,
        frozen_ocean => mc <= MC_1_6 || mc >= MC_1_13,
        mountain_edge => mc <= MC_1_6,
        deep_warm_ocean | the_void => false,
        tall_birch_forest => mc <= MC_1_8 || mc >= MC_1_11,
        dripstone_caves | lush_caves => mc >= MC_1_18,
        _ => true,
    }
}

pub fn get_dimension(id: i32) -> i32 {
    if (small_end_islands..=end_barrens).contains(&id) { return DIM_END; }
    if (soul_sand_valley..=basalt_deltas).contains(&id) { return DIM_NETHER; }
    if id == the_end { return DIM_END; }
    if id == nether_wastes { return DIM_NETHER; }
    DIM_OVERWORLD
}

pub fn get_mutated(mc: i32, id: i32) -> i32 {
    match id {
        plains => sunflower_plains, desert => desert_lakes, mountains => gravelly_mountains, forest => flower_forest,
        taiga => taiga_mountains, swamp => swamp_hills, snowy_tundra => ice_spikes, jungle => modified_jungle,
        jungle_edge => modified_jungle_edge,
        birch_forest => if (MC_1_9..=MC_1_10).contains(&mc) { tall_birch_hills } else { tall_birch_forest },
        birch_forest_hills => if (MC_1_9..=MC_1_10).contains(&mc) { none } else { tall_birch_hills },
        dark_forest => dark_forest_hills, snowy_taiga => snowy_taiga_mountains, giant_tree_taiga => giant_spruce_taiga,
        giant_tree_taiga_hills => giant_spruce_taiga_hills, wooded_mountains => modified_gravelly_mountains,
        savanna => shattered_savanna, savanna_plateau => shattered_savanna_plateau, badlands => eroded_badlands,
        wooded_badlands_plateau => modified_wooded_badlands_plateau, badlands_plateau => modified_badlands_plateau,
        _ => none,
    }
}

pub fn get_category(mc: i32, id: i32) -> i32 {
    match id {
        beach | snowy_beach => beach,
        desert | desert_hills | desert_lakes => desert,
        mountains | mountain_edge | wooded_mountains | gravelly_mountains | modified_gravelly_mountains => mountains,
        forest | wooded_hills | birch_forest | birch_forest_hills | dark_forest | flower_forest | tall_birch_forest |
        tall_birch_hills | dark_forest_hills => forest,
        snowy_tundra | snowy_mountains | ice_spikes => snowy_tundra,
        jungle | jungle_hills | jungle_edge | modified_jungle | modified_jungle_edge | bamboo_jungle | bamboo_jungle_hills => jungle,
        badlands | eroded_badlands | modified_wooded_badlands_plateau | modified_badlands_plateau => mesa,
        wooded_badlands_plateau | badlands_plateau => if mc <= MC_1_15 { mesa } else { badlands_plateau },
        mushroom_fields | mushroom_field_shore => mushroom_fields,
        stone_shore => stone_shore,
        ocean | frozen_ocean | deep_ocean | warm_ocean | lukewarm_ocean | cold_ocean | deep_warm_ocean | deep_lukewarm_ocean |
        deep_cold_ocean | deep_frozen_ocean => ocean,
        plains | sunflower_plains => plains,
        river | frozen_river => river,
        savanna | savanna_plateau | shattered_savanna | shattered_savanna_plateau => savanna,
        swamp | swamp_hills => swamp,
        taiga | taiga_hills | snowy_taiga | snowy_taiga_hills | giant_tree_taiga | giant_tree_taiga_hills | taiga_mountains |
        snowy_taiga_mountains | giant_spruce_taiga | giant_spruce_taiga_hills => taiga,
        nether_wastes | soul_sand_valley | crimson_forest | warped_forest | basalt_deltas => nether_wastes,
        _ => none,
    }
}

pub fn are_similar(mc: i32, id1: i32, id2: i32) -> bool {
    if id1 == id2 { return true; }
    if mc <= MC_1_15 && (id1 == wooded_badlands_plateau || id1 == badlands_plateau) {
        return id2 == wooded_badlands_plateau || id2 == badlands_plateau;
    }
    get_category(mc, id1) == get_category(mc, id2)
}

pub fn is_mesa(id: i32) -> bool {
    matches!(id, badlands | eroded_badlands | modified_wooded_badlands_plateau | modified_badlands_plateau | wooded_badlands_plateau | badlands_plateau)
}
fn bit(id: i32, bits: u64) -> bool { (id as u32) < 64 && ((1u64 << id) & bits) != 0 }
pub fn is_shallow_ocean(id: i32) -> bool {
    bit(id, (1 << ocean) | (1 << frozen_ocean) | (1 << warm_ocean) | (1 << lukewarm_ocean) | (1 << cold_ocean))
}
pub fn is_deep_ocean(id: i32) -> bool {
    bit(id, (1 << deep_ocean) | (1 << deep_warm_ocean) | (1 << deep_lukewarm_ocean) | (1 << deep_cold_ocean) | (1 << deep_frozen_ocean))
}
pub fn is_oceanic(id: i32) -> bool {
    bit(id, (1 << ocean) | (1 << frozen_ocean) | (1 << warm_ocean) | (1 << lukewarm_ocean) | (1 << cold_ocean) |
        (1 << deep_ocean) | (1 << deep_warm_ocean) | (1 << deep_lukewarm_ocean) | (1 << deep_cold_ocean) | (1 << deep_frozen_ocean))
}
pub fn is_snowy(id: i32) -> bool {
    matches!(id, frozen_ocean | frozen_river | snowy_tundra | snowy_mountains | snowy_beach | snowy_taiga | snowy_taiga_hills | ice_spikes | snowy_taiga_mountains)
}
