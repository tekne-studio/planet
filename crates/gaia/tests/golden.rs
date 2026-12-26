//! Golden hashes over what lives, for fixed seeds. A failure here means a
//! change moved a plant or an animal or changed how a plant grows: raise
//! `gaia::VERSION` and write the new hashes in the same change. These run
//! natively and on wasm32 under node (`.cargo/config.toml`), and must agree:
//! `cargo test -p gaia --target wasm32-unknown-unknown --test golden`.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use gaia::fauna::horse::HORSE;
use gaia::fauna::{Herd, Land};
use gaia::flora::Flora;
use glam::DVec2;
use topology::{Address, Sector};
use worldgen::{Generator, Recipe};

const SEEDS: [u64; 4] = [0, 1, 0x0000_0000_dead_beef, u64::MAX];

/// FNV-1a over the room every shape a seed grows takes, and the beds of a
/// square of each sector.
fn flora_fingerprint(seed: u64) -> u64 {
    let generator = Generator::new(Recipe::new(seed)).unwrap();
    let flora = Flora::grow(&generator);
    let mut bytes = Vec::new();
    for shape in flora.shapes() {
        bytes.extend(shape.top.to_le_bytes());
        bytes.extend(
            [shape.wide, shape.reach]
                .iter()
                .flat_map(|x| x.to_le_bytes()),
        );
        bytes.push(u8::from(shape.tree));
    }
    let side = generator.sphere().blocks().side();
    for sector in Sector::ALL {
        let corner = [side / 3, side / 5].map(|x| x + 64 * sector.index() as u32);
        for bed in flora.beds(&generator, sector, corner, 512).iter() {
            bytes.extend(bed.middle.iter().flat_map(|x| x.to_le_bytes()));
            bytes.extend(bed.radius.to_le_bytes());
            bytes.push(bed.petals as u8);
        }
    }
    fnv(&bytes)
}

/// Whether the ground takes a plant, and the layer it rises from.
fn foot(root: Option<Address>) -> [u8; 3] {
    let [low, high] = root.map_or(0, |root| root.h).to_le_bytes();
    [u8::from(root.is_some()), low, high]
}

/// FNV-1a over the bushes sown in a square of each sector, and where each
/// stands.
fn bushes_fingerprint(seed: u64) -> u64 {
    let generator = Generator::new(Recipe::new(seed)).unwrap();
    let flora = Flora::grow(&generator);
    let side = generator.sphere().blocks().side();
    let mut bytes = Vec::new();
    for sector in Sector::ALL {
        let corner = [side / 3, side / 5].map(|x| x + 64 * sector.index() as u32);
        for bush in flora.bushes(&generator, sector, corner, 512) {
            bytes.extend(bush.root.u.to_le_bytes());
            bytes.extend(bush.root.v.to_le_bytes());
            bytes.push(bush.kind);
            bytes.extend(bush.scale.to_bits().to_le_bytes());
            bytes.extend(bush.turn.to_bits().to_le_bytes());
            bytes.extend(foot(bush.rooted(&generator)));
        }
    }
    assert!(!bytes.is_empty(), "a bush");
    fnv(&bytes)
}

/// FNV-1a over the trees sown in a square of each sector, where each
/// stands, and the columns their trunks fill: what a body meets is the same everywhere.
fn trees_fingerprint(seed: u64) -> u64 {
    let generator = Generator::new(Recipe::new(seed)).unwrap();
    let flora = Flora::grow(&generator);
    let sphere = generator.sphere();
    let side = sphere.blocks().side();
    let mut bytes = Vec::new();
    for sector in Sector::ALL {
        let corner = [side / 3, side / 5].map(|x| x + 64 * sector.index() as u32);
        for tree in flora.trees(&generator, sector, corner, 512) {
            bytes.extend(tree.root.u.to_le_bytes());
            bytes.extend(tree.root.v.to_le_bytes());
            bytes.push(tree.kind);
            bytes.extend(tree.scale.to_bits().to_le_bytes());
            bytes.extend(tree.turn.to_bits().to_le_bytes());
            bytes.extend(foot(tree.rooted(&generator)));
            for (column, layers) in tree.trunk(sphere) {
                let numbers = [column[0], column[1], layers.start, layers.end];
                bytes.extend(numbers.iter().flat_map(|x| x.to_le_bytes()));
            }
        }
    }
    assert!(!bytes.is_empty(), "a tree");
    fnv(&bytes)
}

/// FNV-1a.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// A meadow with a pond in it, where a herd turns away.
struct Meadow;

impl Land for Meadow {
    fn walkable(&self, at: DVec2) -> bool {
        at.distance(DVec2::new(30.0, 10.0)) > 12.0
    }
}

/// FNV-1a over the animals a seed makes: the horse's tables and its herd's
/// poses at clocks far apart, and every few seconds over ten minutes, as
/// its animals move and string out. Poses alone, worked in `libm`: how an
/// animal is drawn is each client's, in platform math, and no world
/// depends on its bits.
fn fauna_fingerprint(seed: u64) -> u64 {
    let mut bytes = format!("{HORSE:?}").into_bytes();
    let mut herd = Herd::new(&HORSE, seed);
    for animal in 0..herd.len() {
        bytes.extend(herd.wings_of(animal).unwrap_or("").bytes().chain([0]));
    }
    let dense = (0..200).map(|step| 1e5 + 3.0 * f64::from(step));
    for t in [0.0, 37.5, 1e3, 1e7].into_iter().chain(dense) {
        for animal in 0..herd.len() {
            let pose = herd.pose(animal, t, &Meadow);
            let numbers = [pose.at.x, pose.at.y, pose.heading.x, pose.heading.y]
                .into_iter()
                .chain([pose.speed_mps, pose.turn_rps, pose.graze]);
            bytes.extend(numbers.flat_map(|x| x.to_bits().to_le_bytes()));
        }
    }
    assert!(!herd.is_empty(), "a herd");
    fnv(&bytes)
}

#[test]
fn flora_is_frozen() {
    assert_eq!(gaia::VERSION, 2, "a new version writes its own hashes");
    let got: Vec<u64> = SEEDS.map(flora_fingerprint).to_vec();
    assert_eq!(got, GOLDEN_FLORA, "the flora of gaia 2 changed");
}

#[test]
fn trees_are_frozen() {
    assert_eq!(gaia::VERSION, 2, "a new version writes its own hashes");
    let got: Vec<u64> = SEEDS.map(trees_fingerprint).to_vec();
    assert_eq!(got, GOLDEN_TREES, "the trees of gaia 2 changed");
}

#[test]
fn bushes_are_frozen() {
    assert_eq!(gaia::VERSION, 2, "a new version writes its own hashes");
    let got: Vec<u64> = SEEDS.map(bushes_fingerprint).to_vec();
    assert_eq!(got, GOLDEN_BUSHES, "the bushes of gaia 2 changed");
}

#[test]
fn fauna_is_frozen() {
    assert_eq!(gaia::VERSION, 2, "a new version writes its own hashes");
    let got: Vec<u64> = SEEDS.map(fauna_fingerprint).to_vec();
    assert_eq!(got, GOLDEN_FAUNA, "the fauna of gaia 2 changed");
}

const GOLDEN_FAUNA: [u64; 4] = [
    0x67d2_e6e0_c1e0_72d1,
    0xc217_b0bd_03bf_2a8e,
    0x3041_84a2_98c8_aa63,
    0x7e43_5302_f137_2db2,
];

const GOLDEN_TREES: [u64; 4] = [
    0x8a4b_a81e_d584_01d6,
    0x9cc8_aef1_f741_3d62,
    0xcb28_b014_c07d_29d6,
    0xc140_5317_9b89_cf7d,
];

const GOLDEN_BUSHES: [u64; 4] = [
    0x64a5_5dd2_96cc_7a1a,
    0x4d3b_8d1f_6aca_edc6,
    0x1bd5_5662_e726_7996,
    0x9e85_8d37_e99a_9689,
];

const GOLDEN_FLORA: [u64; 4] = [
    0x1899_c13d_122f_c701,
    0xf150_7f9f_7a75_f820,
    0xc938_c938_a7d3_361c,
    0x8a9d_df62_5c89_9f6a,
];
