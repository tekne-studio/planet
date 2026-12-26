//! What lives grows only in a world with life: a client no world has
//! spoken to draws no plant, and with life on, the same view is a wood.

use std::collections::HashMap;

use client::{Client, Command, Level, Recipe};
use scene::{PatchId, PlantRecord, TerrainChange};

/// What the changes of a client leave drawn: how many meshes plants have,
/// and the plants of each patch that carries any.
#[derive(Default)]
struct Drawn {
    meshes: usize,
    plants: HashMap<PatchId, usize>,
}

impl Drawn {
    /// Settles the view and takes what changed. Each plant names a mesh sent
    /// before it, and the meshes are sent once.
    fn settle(&mut self, client: &mut Client) -> usize {
        client.settled_frame();
        for change in client.drain_terrain_changes() {
            match change {
                TerrainChange::Plants(meshes) => {
                    assert_eq!(self.meshes, 0, "the meshes came twice");
                    self.meshes = meshes.len();
                }
                TerrainChange::Grow(id, Some(plants)) => {
                    let known = |plant: &PlantRecord| usize::from(plant.kind) < self.meshes;
                    assert!(plants.iter().all(known), "a plant with no mesh");
                    self.plants.insert(id, plants.len());
                }
                TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                    self.plants.remove(&id);
                }
                TerrainChange::Add(..) | TerrainChange::Regrow { .. } => {}
            }
        }
        self.plants.values().sum()
    }
}

#[test]
fn plants_grow_only_with_life_and_come_when_it_does() {
    let mut client = Client::new(Recipe::new(0x8d7e_6661_1e10_84c0)).expect("a world");
    client.command(Command::GoTo {
        place: "0-JGC32FR".into(),
    });
    let mut drawn = Drawn::default();
    let plants = drawn.settle(&mut client);
    assert_eq!(plants, 0, "no world has spoken: nothing lives");
    client.rehearse(Level::Admin);
    let plants = drawn.settle(&mut client);
    assert!(plants > 100, "{plants} plants");
}

/// Life going off with the link takes every plant out of the view, and the
/// view is a wood again when life comes back.
#[test]
fn plants_go_with_life_and_come_back_with_it() {
    let mut client = Client::new(Recipe::new(0x8d7e_6661_1e10_84c0)).expect("a world");
    client.command(Command::GoTo {
        place: "0-JGC32FR".into(),
    });
    let mut drawn = Drawn::default();
    client.rehearse(Level::Admin);
    let plants = drawn.settle(&mut client);
    assert!(plants > 100, "{plants} plants with life on");
    client.link_closed();
    let plants = drawn.settle(&mut client);
    assert_eq!(plants, 0, "plants drawn with life off");
    client.rehearse(Level::Admin);
    let plants = drawn.settle(&mut client);
    assert!(plants > 100, "{plants} plants with life back");
}
