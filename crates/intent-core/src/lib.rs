//! Minimal semantic document model. Rendering and evaluation are deliberately
//! kept out of this crate so the world remains usable in headless tests.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EntityId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SemanticKind {
    LightSource,
    ShadowCaster,
    PhysicalMaterial,
    CharacterRig,
    WindSource,
    NarrativeProp,
    Custom(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec2 { pub x: f32, pub y: f32 }
impl Vec2 { pub const ZERO: Self = Self { x: 0.0, y: 0.0 }; }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform2D { pub position: Vec2, pub rotation: f32, pub scale: Vec2 }
impl Default for Transform2D {
    fn default() -> Self { Self { position: Vec2::ZERO, rotation: 0.0, scale: Vec2 { x: 1.0, y: 1.0 } } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light { pub intensity: f32, pub radius: f32 }
impl Default for Light { fn default() -> Self { Self { intensity: 1.0, radius: 0.25 } } }

#[derive(Clone, Debug, PartialEq)]
pub struct EntityRecord {
    pub name: String,
    pub intent: SemanticKind,
    pub transform: Transform2D,
    pub light: Option<Light>,
    /// Monotonic component revision, incremented by document mutations.
    pub revision: u64,
}
impl EntityRecord {
    pub fn new(name: impl Into<String>, intent: SemanticKind) -> Self {
        Self { name: name.into(), intent, transform: Transform2D::default(), light: None, revision: 0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    entities: BTreeMap<EntityId, EntityRecord>,
    next_id: u64,
}
impl World {
    pub fn spawn(&mut self, record: EntityRecord) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        self.entities.insert(id, record);
        id
    }
    pub fn get(&self, id: EntityId) -> Option<&EntityRecord> { self.entities.get(&id) }
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut EntityRecord> { self.entities.get_mut(&id) }
    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &EntityRecord)> {
        self.entities.iter().map(|(id, record)| (*id, record))
    }
    pub fn len(&self) -> usize { self.entities.len() }
    pub fn is_empty(&self) -> bool { self.entities.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_stable_and_iteration_is_ordered() {
        let mut world = World::default();
        let a = world.spawn(EntityRecord::new("A", SemanticKind::LightSource));
        let b = world.spawn(EntityRecord::new("B", SemanticKind::ShadowCaster));
        assert_eq!((a, b), (EntityId(0), EntityId(1)));
        assert_eq!(world.iter().map(|(id, _)| id).collect::<Vec<_>>(), vec![a, b]);
    }
}
