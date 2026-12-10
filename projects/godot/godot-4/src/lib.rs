// rust-analyzer chokes on gdext's `#[godot_api]`/`#[func]` expansions, so under
// the `rust_analyzer` cfg (set only by the editor, see ../../rust-analyzer.toml)
// the impl is dropped. The real compiler never sets it.
#![allow(unexpected_cfgs)]

use std::sync::Arc;

use everyone_library::{Client, ProtocolBool3, ProtocolQuaternion, ProtocolVector3};
use godot::prelude::*;

struct EveryoneClientExtension;

#[gdextension]
unsafe impl ExtensionLibrary for EveryoneClientExtension {}

fn sign(value: bool) -> f32 {
    if value {
        1.0
    } else {
        -1.0
    }
}

fn make_pets(pets: &[everyone_library::PetRender]) -> VarDictionary {
    let mut result = VarDictionary::new();
    for (index, pet) in pets.iter().enumerate() {
        let mut entry = VarDictionary::new();
        entry.set(
            "position",
            Vector3::new(pet.position[0], pet.position[1], pet.position[2]),
        );
        entry.set(
            "rotation",
            Quaternion::new(
                pet.rotation[0],
                pet.rotation[1],
                pet.rotation[2],
                pet.rotation[3],
            ),
        );
        result.set(index as i64, &entry);
    }
    result
}

#[derive(GodotClass, Default)]
#[class(base=RefCounted, init)]
struct EveryoneClient {
    client: Option<Arc<Client>>,
}

#[cfg(not(rust_analyzer))]
#[godot_api]
impl EveryoneClient {
    #[func]
    fn start(&mut self, rai_pal_host: GString, log_path: GString) {
        if self.client.is_some() {
            return;
        }
        self.client = Some(everyone_library::start_client(
            Some(rai_pal_host.to_string().as_str()),
            Some(log_path.to_string().as_str()),
        ));
    }

    #[func]
    fn stop(&mut self) {
        if let Some(client) = self.client.take() {
            client.shutdown();
        }
    }

    #[func]
    fn set_engine_space(
        &mut self,
        units_per_meter: f64,
        right: Vector3,
        forward: Vector3,
        up: Vector3,
    ) {
        let Some(client) = &self.client else {
            return;
        };
        client.local.set_engine_space(
            units_per_meter as f32,
            [right.x, right.y, right.z],
            [forward.x, forward.y, forward.z],
            [up.x, up.y, up.z],
        );
    }

    #[func]
    fn set_camera_mode(&mut self, first_person: bool) {
        everyone_library::set_camera_mode(Some(first_person));
    }

    #[func]
    fn set_player_pose(&mut self, position: Vector3, rotation: Quaternion) {
        let Some(client) = &self.client else {
            return;
        };
        client.local.set_player_pose(
            ProtocolVector3 {
                x: position.x,
                y: position.y,
                z: position.z,
            },
            ProtocolQuaternion {
                x: rotation.x,
                y: rotation.y,
                z: rotation.z,
                w: rotation.w,
            },
        );
    }

    #[func]
    fn set_camera_pose(
        &mut self,
        position: Vector3,
        rotation: Quaternion,
        scale_x: f64,
        scale_y: f64,
        fov: f64,
    ) {
        let Some(client) = &self.client else {
            return;
        };
        client.local.set_camera_pose(
            ProtocolVector3 {
                x: position.x,
                y: position.y,
                z: position.z,
            },
            ProtocolQuaternion {
                x: rotation.x,
                y: rotation.y,
                z: rotation.z,
                w: rotation.w,
            },
            scale_x as f32,
            scale_y as f32,
            fov as f32,
        );
    }

    #[func]
    fn set_local_scene(
        &mut self,
        scene: i32,
        origin: i32,
        sign_x: bool,
        sign_y: bool,
        sign_z: bool,
    ) {
        let Some(client) = &self.client else {
            return;
        };
        client.set_local_scene(
            scene,
            origin,
            ProtocolBool3 {
                x: sign_x,
                y: sign_y,
                z: sign_z,
            },
        );
    }

    #[func]
    fn submit_scene_dump(&self, text: GString, copied: bool) {
        let Some(client) = &self.client else {
            return;
        };
        client.submit_scene_dump(&text.to_string(), copied);
    }

    #[func]
    fn units_per_meter(&self) -> f64 {
        let Some(client) = &self.client else {
            return 1.0;
        };
        f64::from(client.local.units_per_meter())
    }

    #[func]
    fn origin_id(&self, path: GString) -> i32 {
        everyone_library::origin_id(&path.to_string())
    }

    #[func]
    fn set_origin_transform(&self, id: i32, position: Vector3, rotation: Quaternion) {
        let Some(client) = &self.client else {
            return;
        };
        let inv = 1.0 / client.local.units_per_meter();
        client.set_origin_transform(
            id,
            ProtocolVector3 {
                x: position.x * inv,
                y: position.y * inv,
                z: position.z * inv,
            },
            ProtocolQuaternion {
                x: rotation.x,
                y: rotation.y,
                z: rotation.z,
                w: rotation.w,
            },
        );
    }

    #[func]
    fn clear_origins(&self) {
        if let Some(client) = &self.client {
            client.clear_origins();
        }
    }

    #[func]
    fn render_frame(&mut self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(client) = &self.client else {
            return dict;
        };
        let frame = everyone_library::render::frame(client);

        let mut players = VarDictionary::new();
        for player in &frame.players {
            let mut entry = VarDictionary::new();
            entry.set(
                "position",
                Vector3::new(player.position[0], player.position[1], player.position[2]),
            );
            entry.set(
                "rotation",
                Quaternion::new(
                    player.rotation[0],
                    player.rotation[1],
                    player.rotation[2],
                    player.rotation[3],
                ),
            );
            entry.set("pet_count", player.pets.len() as i64);
            entry.set("pets", &make_pets(&player.pets));
            players.set(player.id, &entry);
        }
        dict.set("players", &players);

        let mut collectibles = VarDictionary::new();
        for collectible in &frame.collectibles {
            let mut entry = VarDictionary::new();
            entry.set(
                "position",
                Vector3::new(
                    collectible.position[0],
                    collectible.position[1],
                    collectible.position[2],
                ),
            );
            entry.set("origin", i64::from(collectible.origin));
            collectibles.set(collectible.id, &entry);
        }
        dict.set("collectibles", &collectibles);

        dict.set("local_pet_count", frame.local_pets.len() as i64);
        dict.set("local_pets", &make_pets(&frame.local_pets));
        dict
    }

    #[func]
    fn poll_event(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(event) = self.client.as_ref().and_then(|client| client.poll_event()) else {
            return dict;
        };

        let signs = event.scale_signs;
        dict.set("kind", i64::from(event.kind));
        dict.set("player_id", i64::from(event.player_id));
        dict.set("scene", i64::from(event.scene));
        dict.set("origin", i64::from(event.origin));
        dict.set("pet_count", event.pet_count as i64);
        dict.set(
            "scale_signs",
            Vector3::new(sign(signs.x), sign(signs.y), sign(signs.z)),
        );
        dict.set(
            "position",
            Vector3::new(event.position.x, event.position.y, event.position.z),
        );
        dict.set(
            "rotation",
            Quaternion::new(
                event.rotation.x,
                event.rotation.y,
                event.rotation.z,
                event.rotation.w,
            ),
        );
        dict.set("collectible_id", i64::from(event.collectible_id));
        dict.set("request_id", i64::from(event.request_id));
        dict
    }

    #[func]
    fn object_search_count(&self, kind: i32, include: bool) -> i32 {
        let Some(client) = &self.client else {
            return 0;
        };
        let settings = client.settings();
        let search = match kind {
            0 => &settings.local_player,
            1 => &settings.main_camera,
            2 => &settings.origin,
            _ => return 0,
        };
        let queries = if include {
            &search.include
        } else {
            &search.exclude
        };
        queries.len() as i32
    }

    #[func]
    fn object_search_query(&self, kind: i32, include: bool, index: i32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(client) = &self.client else {
            return dict;
        };
        let settings = client.settings();
        let search = match kind {
            0 => &settings.local_player,
            1 => &settings.main_camera,
            2 => &settings.origin,
            _ => return dict,
        };
        let queries = if include {
            &search.include
        } else {
            &search.exclude
        };
        let Some(query) = queries.get(index.max(0) as usize) else {
            return dict;
        };
        dict.set("component", query.component.as_str());
        dict.set("tag", query.tag.as_str());
        dict.set("object_name", query.object_name.as_str());
        dict.set("child_path", query.child_path.as_str());
        dict
    }

    #[func]
    fn inspection_query_count(&self, id: i32, include: bool) -> i32 {
        everyone_library::inspection_query_count(id, include)
    }

    #[func]
    fn inspection_query(&self, id: i32, include: bool, index: i32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some((component, tag, object_name, child_path)) =
            everyone_library::inspection_query(id, include, index)
        else {
            return dict;
        };
        dict.set("component", component);
        dict.set("tag", tag);
        dict.set("object_name", object_name);
        dict.set("child_path", child_path);
        dict
    }

    #[func]
    fn inspection_offset(&self, id: i32) -> i32 {
        everyone_library::inspection_offset(id)
    }

    #[func]
    fn inspection_limit(&self, id: i32) -> i32 {
        everyone_library::inspection_limit(id)
    }

    #[func]
    fn submit_inspection_result(&self, id: i32, json: GString) {
        everyone_library::submit_inspection_result(id, &json.to_string());
    }

    #[func]
    fn shape_box_count(&self, shape: i32) -> i32 {
        everyone_library::shapes::boxes(shape).len() as i32
    }

    #[func]
    fn shape_box(&self, shape: i32, index: i32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(box_) = everyone_library::shapes::boxes(shape).get(index as usize) else {
            return dict;
        };
        dict.set(
            "position",
            Vector3::new(box_.position[0], box_.position[1], box_.position[2]),
        );
        dict.set(
            "rotation",
            Quaternion::new(
                box_.rotation[0],
                box_.rotation[1],
                box_.rotation[2],
                box_.rotation[3],
            ),
        );
        dict.set(
            "scale",
            Vector3::new(box_.scale[0], box_.scale[1], box_.scale[2]),
        );
        dict.set("mesh", i64::from(box_.mesh));
        dict.set("material", i64::from(box_.material));
        dict
    }
}
