//! The scene and scripts the demo starts from, after the web's `seed.ts`: the harbor's pier scene at
//! dusk.

use crate::model::{PrefabId, Scene, Script, Thing, Vector3};

const BEAM: &str = r#"-- Turns the lighthouse's lantern and its beam while the scene plays.
local speed = 40 -- degrees a second

print("Beam turning at " .. speed .. " degrees a second")

function update(dt)
  self.rotation.y = self.rotation.y + speed * dt
end
"#;

const BOB: &str = r#"-- Rocks a buoy on the swell.
local height = 0.25 -- meters up and down
local period = 3 -- seconds for one swell

local base = self.position.y
print("Bobbing " .. height .. " m every " .. period .. " s")

function update(dt)
  local phase = time / period * 2 * math.pi
  self.position.y = base + height * math.sin(phase)
  self.rotation.z = 6 * math.cos(phase)
end
"#;

const SAIL: &str = r#"-- Takes the trawler out of the harbor and back, round a circle.
local radius = 9 -- meters from the harbor mouth
local lap = 40 -- seconds for a lap

local cx = self.position.x
local cz = self.position.z + radius
local laps = 0
print("Sailing a lap of " .. lap .. " s")

function update(dt)
  local angle = time / lap * 2 * math.pi
  self.position.x = cx + radius * math.sin(angle)
  self.position.z = cz - radius * math.cos(angle)
  self.rotation.y = 90 - angle * 180 / math.pi
  local done = math.floor(time / lap)
  if done > laps then
    laps = done
    print("Lap " .. laps .. " done, back at the harbor mouth")
  end
end
"#;

pub fn seed_scripts() -> Vec<Script> {
    [("beam.lua", BEAM), ("buoy_bob.lua", BOB), ("sail.lua", SAIL)]
        .into_iter()
        .map(|(id, source)| Script {
            id: id.into(),
            name: id.into(),
            source: source.into(),
        })
        .collect()
}

/// An object at the origin, upright, its size one, shown and with no script, until told otherwise.
fn thing(id: &str, name: &str, prefab: PrefabId, color: &str) -> Thing {
    Thing {
        id: id.into(),
        name: name.into(),
        prefab,
        position: [0.0; 3],
        rotation: [0.0; 3],
        scale: [1.0; 3],
        color: color.into(),
        visible: true,
        script: None,
    }
}

fn at(mut thing: Thing, position: Vector3) -> Thing {
    thing.position = position;
    thing
}

fn turned(mut thing: Thing, rotation: Vector3) -> Thing {
    thing.rotation = rotation;
    thing
}

fn scripted(mut thing: Thing, script: &str) -> Thing {
    thing.script = Some(script.into());
    thing
}

pub fn seed_scenes() -> Vec<Scene> {
    use PrefabId::*;
    let rock = Thing {
        scale: [1.4, 1.0, 1.2],
        ..at(thing("rock", "Rock", Rock, "#696969"), [9.0, 0.0, -6.0])
    };
    vec![Scene {
        id: "pier-scene".into(),
        name: "Pier scene".into(),
        things: vec![
            scripted(
                at(
                    thing("lighthouse", "Lighthouse", Lighthouse, "#b22222"),
                    [5.0, 0.0, -3.0],
                ),
                "beam.lua",
            ),
            turned(
                at(thing("pier", "Pier", Pier, "#cd853f"), [-4.0, 0.0, 1.0]),
                [0.0, 28.6, 0.0],
            ),
            scripted(
                at(thing("buoy-red", "Buoy red", Buoy, "#b22222"), [1.0, 0.0, 4.0]),
                "buoy_bob.lua",
            ),
            scripted(
                at(thing("buoy-green", "Buoy green", Buoy, "#2e8b57"), [8.0, 0.0, 2.0]),
                "buoy_bob.lua",
            ),
            scripted(
                turned(
                    at(thing("trawler", "Trawler", Trawler, "#4682b4"), [-1.0, 0.0, -5.0]),
                    [0.0, -17.2, 0.0],
                ),
                "sail.lua",
            ),
            turned(
                at(thing("skiff", "Skiff", Skiff, "#2e8b57"), [-7.5, 0.0, 5.0]),
                [0.0, 40.0, 0.0],
            ),
            rock,
        ],
    }]
}
