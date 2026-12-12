use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use everyone_protocol::message_types::{Bool3, Quaternion, Vector3};

pub const KIND_PLAYER_JOIN: i32 = 0;
pub const KIND_PLAYER_UPDATE: i32 = 1;
pub const KIND_NOTE: i32 = 2;
pub const KIND_COLLECTIBLE_NEARBY: i32 = 3;
pub const KIND_CONNECTED: i32 = 5;
pub const KIND_DISCONNECTED: i32 = 6;
pub const KIND_SCENE_DUMP: i32 = 7;
pub const KIND_SETTINGS_RELOADED: i32 = 8;
pub const KIND_INSPECT: i32 = 9;
pub const KIND_SEARCH_OBJECTS: i32 = 10;
pub const KIND_LIST_OBJECTS: i32 = 11;
pub const KIND_LIST_CHILDREN: i32 = 12;

#[derive(Clone, Debug, Default)]
pub struct Event {
    pub kind: i32,
    pub player_id: i32,
    pub scene: i32,
    pub origin: i32,
    pub pet_count: u32,
    pub scale_signs: Bool3,
    pub position: Vector3,
    pub rotation: Quaternion,
    pub collectible_id: i32,
    pub request_id: i32,
}

impl Event {
    pub fn player_join(player_id: i32) -> Self {
        Self {
            kind: KIND_PLAYER_JOIN,
            player_id,
            ..Self::default()
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn player_update(
        player_id: i32,
        scene: i32,
        origin: i32,
        pet_count: u32,
        scale_signs: Bool3,
        position: Vector3,
        rotation: Quaternion,
    ) -> Self {
        Self {
            kind: KIND_PLAYER_UPDATE,
            player_id,
            scene,
            origin,
            pet_count,
            scale_signs,
            position,
            rotation,
            ..Self::default()
        }
    }

    pub fn note(position: Vector3, origin: i32) -> Self {
        Self {
            kind: KIND_NOTE,
            position,
            origin,
            ..Self::default()
        }
    }

    pub fn collectible_nearby(collectible_id: i32, position: Vector3, origin: i32) -> Self {
        Self {
            kind: KIND_COLLECTIBLE_NEARBY,
            collectible_id,
            position,
            origin,
            ..Self::default()
        }
    }

    pub fn connected() -> Self {
        Self {
            kind: KIND_CONNECTED,
            ..Self::default()
        }
    }

    pub fn disconnected() -> Self {
        Self {
            kind: KIND_DISCONNECTED,
            ..Self::default()
        }
    }

    pub fn scene_dump_request() -> Self {
        Self {
            kind: KIND_SCENE_DUMP,
            ..Self::default()
        }
    }

    pub fn settings_reloaded() -> Self {
        Self {
            kind: KIND_SETTINGS_RELOADED,
            ..Self::default()
        }
    }

    pub fn inspection(kind: i32, request_id: i32) -> Self {
        Self {
            kind,
            request_id,
            ..Self::default()
        }
    }
}

// Bounded so a mod that stops polling can't grow the queue without bound.
pub struct EventQueue {
    queue: Mutex<VecDeque<Event>>,
    limit: usize,
}

impl EventQueue {
    pub fn new(limit: usize) -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            limit,
        }
    }

    pub fn push(&self, event: Event) {
        let mut queue = lock(&self.queue);
        if queue.len() >= self.limit {
            queue.pop_front();
        }
        queue.push_back(event);
    }

    pub fn pop(&self) -> Option<Event> {
        lock(&self.queue).pop_front()
    }
}

impl Default for EventQueue {
    fn default() -> Self {
        Self::new(4096)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
