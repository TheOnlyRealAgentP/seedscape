// Static data: dimensions, structures and biome groups.
// Structure type ids match the cubiomes StructureType enum.

export const MC_1_18 = 22; // cubiomes version enum (verified at startup against names)

// Dimensions are data-driven: add a new entry here when the generator supports a new one.
export const DIMENSIONS = [
  { id: 0, key: 'overworld', name: 'Overworld', minName: null, bg: '#0d1b2a' },
  { id: -1, key: 'nether', name: 'Nether', minName: '1.0', bg: '#1a0707' },
  { id: 1, key: 'end', name: 'The End', minName: '1.0', bg: '#06060c' },
];

// shape: circle | square | diamond | triangle | hex ; maxBpp = most zoomed-out level where shown
export const STRUCTURES = [
  { t: 5, key: 'village', name: 'Village', dim: 0, color: '#d9a441', glyph: 'V', shape: 'circle', maxBpp: 32 },
  { t: 1, key: 'desert_pyramid', name: 'Desert Pyramid', dim: 0, color: '#e8c872', glyph: 'P', shape: 'triangle', maxBpp: 16 },
  { t: 2, key: 'jungle_temple', name: 'Jungle Temple', dim: 0, color: '#3f9a3a', glyph: 'J', shape: 'triangle', maxBpp: 16 },
  { t: 3, key: 'swamp_hut', name: 'Witch Hut', dim: 0, color: '#6b5a8e', glyph: 'W', shape: 'square', maxBpp: 16 },
  { t: 4, key: 'igloo', name: 'Igloo', dim: 0, color: '#bfe3f5', glyph: 'I', shape: 'circle', maxBpp: 16 },
  { t: 10, key: 'outpost', name: 'Pillager Outpost', dim: 0, color: '#8a6a4a', glyph: 'O', shape: 'square', maxBpp: 32 },
  { t: 9, key: 'mansion', name: 'Woodland Mansion', dim: 0, color: '#6e4426', glyph: 'M', shape: 'hex', maxBpp: 256 },
  { t: 8, key: 'monument', name: 'Ocean Monument', dim: 0, color: '#38c4b4', glyph: 'Mo', shape: 'hex', maxBpp: 32 },
  { t: 6, key: 'ocean_ruin', name: 'Ocean Ruin', dim: 0, color: '#5c8fa8', glyph: 'R', shape: 'diamond', maxBpp: 4 },
  { t: 7, key: 'shipwreck', name: 'Shipwreck', dim: 0, color: '#a07850', glyph: 'S', shape: 'diamond', maxBpp: 4 },
  { t: 11, key: 'ruined_portal', name: 'Ruined Portal', dim: 0, color: '#8b3fd1', glyph: 'rp', shape: 'square', maxBpp: 4 },
  { t: 13, key: 'ancient_city', name: 'Ancient City', dim: 0, color: '#1f6f78', glyph: 'A', shape: 'hex', maxBpp: 32 },
  { t: 23, key: 'trail_ruins', name: 'Trail Ruins', dim: 0, color: '#b5704d', glyph: 'T', shape: 'diamond', maxBpp: 16 },
  { t: 24, key: 'trial_chambers', name: 'Trial Chambers', dim: 0, color: '#c77a2c', glyph: 'TC', shape: 'hex', maxBpp: 16 },
  { t: 14, key: 'treasure', name: 'Buried Treasure', dim: 0, color: '#f2d64b', glyph: 'X', shape: 'circle', maxBpp: 2 },
  { t: 16, key: 'desert_well', name: 'Desert Well', dim: 0, color: '#d8c38f', glyph: 'w', shape: 'circle', maxBpp: 2, off: true },
  { t: 18, key: 'fortress', name: 'Nether Fortress', dim: -1, color: '#7a2b2b', glyph: 'F', shape: 'hex', maxBpp: 32 },
  { t: 19, key: 'bastion', name: 'Bastion Remnant', dim: -1, color: '#3b3b44', glyph: 'B', shape: 'hex', maxBpp: 32 },
  { t: 12, key: 'ruined_portal_n', name: 'Ruined Portal', dim: -1, color: '#8b3fd1', glyph: 'rp', shape: 'square', maxBpp: 8 },
  { t: 20, key: 'end_city', name: 'End City', dim: 1, color: '#c9a0dc', glyph: 'E', shape: 'hex', maxBpp: 32 },
  { t: 21, key: 'end_gateway', name: 'End Gateway (scattered)', dim: 1, color: '#7df9ff', glyph: 'g', shape: 'circle', maxBpp: 4, off: true },
];

// Points computed once per world, not per region
export const WORLD_POINTS = [
  { key: 'spawn', name: 'World Spawn', dim: 0, color: '#ffffff', glyph: '★', shape: 'star' },
  { key: 'stronghold', name: 'Stronghold', dim: 0, color: '#9aa7b8', glyph: 'SH', shape: 'hex', minMc: 3 },
  { key: 'gateway_ring', name: 'End Gateway (ring)', dim: 1, color: '#7df9ff', glyph: 'G', shape: 'circle', minMc: 12 },
];

export const OVERLAYS = [
  { key: 'slime', name: 'Slime Chunks', dim: 0, color: '#6fdc5a', maxBpp: 4, off: true },
  { key: 'grid', name: 'Chunk / Region Grid', dim: null, color: '#ffffff', off: true },
  { key: 'shade', name: 'Terrain Shading', dim: null, color: '#cccccc' },
  { key: 'borders', name: 'Biome Borders', dim: null, color: '#2a2f36' },
  { key: 'labels', name: 'Biome Labels', dim: null, color: '#ffffff' },
  { key: 'terrain3d', name: '3D terrain when zoomed in', dim: null, color: '#6a8f4e' },
];
/** Display toggles kept per browser (state keys). */
export const DISPLAY_KEYS = ['shade', 'borders', 'labels', 'terrain3d', 'shotLabel', 'dimOthers'];

// Sketch / sandbox biome groups. Matching is by resource name, first match wins.
export const BIOME_GROUPS = [
  { key: 'ocean', name: 'Ocean', color: '#2b5ea8', re: /ocean/ },
  { key: 'river', name: 'River', color: '#3f86d6', re: /river/ },
  { key: 'beach', name: 'Beach', color: '#e6d9a2', re: /beach|shore/ },
  { key: 'mushroom', name: 'Mushroom', color: '#b55cc4', re: /mushroom/ },
  { key: 'badlands', name: 'Badlands', color: '#c8643a', re: /badlands|mesa/ },
  { key: 'desert', name: 'Desert', color: '#e9cf7b', re: /desert/ },
  { key: 'snowy', name: 'Snowy / Ice', color: '#e8f2fa', re: /snow|frozen|ice|grove|jagged_peaks/ },
  { key: 'mountain', name: 'Mountains', color: '#8c8f93', re: /peaks|hills|mountain|extreme|windswept|stony|gravelly/ },
  { key: 'jungle', name: 'Jungle', color: '#2f8a2a', re: /jungle|bamboo/ },
  { key: 'swamp', name: 'Swamp', color: '#4d6b4a', re: /swamp|mangrove/ },
  { key: 'savanna', name: 'Savanna', color: '#b5ad59', re: /savanna|shattered/ },
  { key: 'cherry', name: 'Cherry Grove', color: '#f2a7c7', re: /cherry/ },
  { key: 'taiga', name: 'Taiga', color: '#3d6e5e', re: /taiga/ },
  { key: 'forest', name: 'Forest', color: '#3c7a32', re: /forest|wood|pale_garden/ },
  { key: 'plains', name: 'Plains', color: '#8db360', re: /plains|meadow|sunflower/ },
];

export function groupOfBiome(name) {
  if (!name) return null;
  for (const g of BIOME_GROUPS) if (g.re.test(name)) return g.key;
  return null;
}

export function prettyBiome(name) {
  return name ? name.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase()) : '?';
}

// Friendly labels for cubiomes version names
export function prettyVersion(name) {
  if (!name) return '?';
  if (/WD/.test(name)) return '1.21.4+ (latest)';
  return name;
}

// Bedrock accuracy, from research (see README "Bedrock accuracy").
//  verified: placement + biome rule match in-game / Chunkbase reference points
//  agreed:   placement agrees across three independent implementations; biome filter approximate
//  inferred: placement agreed, but type split or extra rule is inferred (not confirmed in-game)
export const BEDROCK_CONFIDENCE = {
  village: 'verified', desert_pyramid: 'verified', jungle_temple: 'verified', swamp_hut: 'verified', igloo: 'verified',
  monument: 'agreed', mansion: 'agreed', outpost: 'agreed', ocean_ruin: 'agreed', shipwreck: 'agreed',
  ruined_portal: 'agreed', ancient_city: 'agreed', treasure: 'agreed', trail_ruins: 'agreed', trial_chambers: 'agreed',
  ruined_portal_n: 'agreed', fortress: 'inferred', bastion: 'inferred', end_city: 'inferred',
};
export const CONFIDENCE_TEXT = {
  verified: 'Matches in-game / reference coordinates',
  agreed: 'Placement agrees across 3 independent tools; biome filter may differ near edges',
  inferred: 'Placement agreed; fortress-vs-bastion split / End City rule is inferred',
};
