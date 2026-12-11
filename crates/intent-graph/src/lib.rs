//! Deterministic semantic DAG, incremental invalidation, and undoable edits.
use intent_core::{EntityId, EntityRecord, Light, SemanticKind, Transform2D, World};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NodeId(pub u64);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum NodeKind { EntitySource(EntityId), LightField, ShadowField, PaintComposite, CollisionField, ClothField, WindField, TimelineSample }
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum EdgeKind { Illuminates, Occludes, Deforms, CollidesWith, KeyedBy, AdvectedBy }

#[derive(Clone, Debug)]
pub struct GraphNode {
    pub kind: NodeKind,
    pub revision: u64,
    pub last_computed_revision: u64,
    pub dirty: bool,
    pub dirty_tiles: BTreeSet<(u32, u32)>,
}
impl GraphNode { fn new(kind: NodeKind) -> Self { Self { kind, revision: 0, last_computed_revision: 0, dirty: false, dirty_tiles: BTreeSet::new() } } }

#[derive(Clone, Debug, Default)]
pub struct SemanticGraph {
    nodes: BTreeMap<NodeId, GraphNode>,
    /// Edges are stored upstream -> downstream; ordered sets make traversal deterministic.
    outgoing: BTreeMap<NodeId, BTreeSet<(NodeId, EdgeKind)>>,
    next_node: u64,
    topological_cache: Option<Vec<NodeId>>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GraphError { MissingNode(NodeId), Cycle, MissingEntity(EntityId), InvalidValue(&'static str), NoUndo, NoRedo }
impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for GraphError {}

impl SemanticGraph {
    pub fn add_node(&mut self, kind: NodeKind) -> NodeId {
        let id = NodeId(self.next_node); self.next_node += 1;
        self.nodes.insert(id, GraphNode::new(kind)); self.outgoing.insert(id, BTreeSet::new());
        self.topological_cache = None; id
    }
    pub fn node(&self, id: NodeId) -> Option<&GraphNode> { self.nodes.get(&id) }
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &GraphNode)> { self.nodes.iter().map(|(id, n)| (*id, n)) }
    pub fn add_edge(&mut self, from: NodeId, to: NodeId, kind: EdgeKind) -> Result<(), GraphError> {
        if !self.nodes.contains_key(&from) { return Err(GraphError::MissingNode(from)); }
        if !self.nodes.contains_key(&to) { return Err(GraphError::MissingNode(to)); }
        if from == to || self.reachable(to, from) { return Err(GraphError::Cycle); }
        self.outgoing.get_mut(&from).expect("validated node").insert((to, kind));
        self.topological_cache = None; Ok(())
    }
    fn reachable(&self, start: NodeId, target: NodeId) -> bool {
        let mut seen = BTreeSet::new(); let mut queue = VecDeque::from([start]);
        while let Some(n) = queue.pop_front() {
            if n == target { return true; }
            if seen.insert(n) { if let Some(edges) = self.outgoing.get(&n) { queue.extend(edges.iter().map(|(to, _)| *to)); } }
        }
        false
    }
    fn topo(&mut self) -> Result<&[NodeId], GraphError> {
        if self.topological_cache.is_none() {
            let mut indegree: BTreeMap<NodeId, usize> = self.nodes.keys().map(|id| (*id, 0)).collect();
            for edges in self.outgoing.values() { for (to, _) in edges { *indegree.get_mut(to).expect("edge endpoint") += 1; } }
            let mut ready: BTreeSet<NodeId> = indegree.iter().filter_map(|(id, d)| (*d == 0).then_some(*id)).collect();
            let mut order = Vec::with_capacity(self.nodes.len());
            while let Some(id) = ready.pop_first() {
                order.push(id);
                if let Some(edges) = self.outgoing.get(&id) { for (to, _) in edges {
                    let d = indegree.get_mut(to).expect("edge endpoint"); *d -= 1; if *d == 0 { ready.insert(*to); }
                }}
            }
            if order.len() != self.nodes.len() { return Err(GraphError::Cycle); }
            self.topological_cache = Some(order);
        }
        Ok(self.topological_cache.as_deref().expect("cache set"))
    }
    /// Mark a source changed and propagate dirtiness to all downstream nodes.
    pub fn invalidate(&mut self, source: NodeId, revision: u64, tiles: impl IntoIterator<Item=(u32,u32)>) -> Result<usize, GraphError> {
        if !self.nodes.contains_key(&source) { return Err(GraphError::MissingNode(source)); }
        let mut reached = BTreeSet::new(); let mut queue = VecDeque::from([source]);
        while let Some(id) = queue.pop_front() { if reached.insert(id) { if let Some(edges) = self.outgoing.get(&id) { queue.extend(edges.iter().map(|(to, _)| *to)); } } }
        for id in &reached { let n = self.nodes.get_mut(id).expect("reached node"); n.dirty = true; n.revision = n.revision.max(revision); }
        let source_node = self.nodes.get_mut(&source).expect("validated source");
        source_node.dirty_tiles.extend(tiles);
        Ok(reached.len())
    }
    /// Return dirty nodes in deterministic topological order and mark their
    /// current revisions as computed. Actual GPU/CPU node work is supplied by a backend.
    pub fn evaluate_dirty(&mut self) -> Result<Vec<NodeId>, GraphError> {
        let order = self.topo()?.to_vec();
        let dirty: Vec<_> = order.into_iter().filter(|id| self.nodes[id].dirty).collect();
        for id in &dirty { let n = self.nodes.get_mut(id).expect("ordered node"); n.dirty = false; n.last_computed_revision = n.revision; n.dirty_tiles.clear(); }
        Ok(dirty)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Transaction {
    Spawn { record: EntityRecord },
    SetTransform { entity: EntityId, value: Transform2D },
    SetIntent { entity: EntityId, value: SemanticKind },
    SetLight { entity: EntityId, value: Option<Light> },
}
#[derive(Clone, Debug)]
struct Snapshot { world: World, graph: SemanticGraph }
/// Snapshot-backed undo/redo is intentionally simple for v0.1; compact inverse
/// transactions can replace it once the data model stabilizes.
#[derive(Clone, Debug, Default)]
pub struct History { undo: Vec<Snapshot>, redo: Vec<Snapshot>, revision: u64, log: Vec<Transaction>, cursor: usize }
impl History {
    pub fn revision(&self) -> u64 { self.revision }
    /// Transactions up to the current undo/redo cursor.
    pub fn transactions(&self) -> &[Transaction] { &self.log[..self.cursor] }
    pub fn apply(&mut self, world: &mut World, graph: &mut SemanticGraph, tx: Transaction, entity_nodes: &BTreeMap<EntityId, NodeId>) -> Result<Option<EntityId>, GraphError> {
        let changed_entity = match &tx {
            Transaction::Spawn { .. } => None,
            Transaction::SetTransform { entity, .. } | Transaction::SetIntent { entity, .. } | Transaction::SetLight { entity, .. } => Some(*entity),
        };
        if let Some(entity) = changed_entity {
            if world.get(entity).is_none() { return Err(GraphError::MissingEntity(entity)); }
            let node = *entity_nodes.get(&entity).ok_or(GraphError::MissingEntity(entity))?;
            if graph.node(node).is_none() { return Err(GraphError::MissingNode(node)); }
        }
        // Validate values before recording history, so rejected edits are atomic.
        match &tx {
            Transaction::SetTransform { value, .. } if !value.position.x.is_finite() || !value.position.y.is_finite() || !value.rotation.is_finite() || !value.scale.x.is_finite() || !value.scale.y.is_finite() => return Err(GraphError::InvalidValue("transform must be finite")),
            Transaction::SetLight { value: Some(light), .. } if !light.intensity.is_finite() || !light.radius.is_finite() || light.intensity < 0.0 || light.radius < 0.0 => return Err(GraphError::InvalidValue("light values must be finite and non-negative")),
            _ => {}
        }
        self.undo.push(Snapshot { world: world.clone(), graph: graph.clone() }); self.redo.clear();
        self.log.truncate(self.cursor);
        self.log.push(tx.clone());
        self.cursor += 1;
        let spawned = match tx {
            Transaction::Spawn { record } => Some(world.spawn(record)),
            Transaction::SetTransform { entity, value } => { let r = world.get_mut(entity).expect("validated entity"); r.transform = value; r.revision += 1; None },
            Transaction::SetIntent { entity, value } => { let r = world.get_mut(entity).expect("validated entity"); r.intent = value; r.revision += 1; None },
            Transaction::SetLight { entity, value } => { let r = world.get_mut(entity).expect("validated entity"); r.light = value; r.revision += 1; None },
        };
        self.revision += 1;
        if let Some(entity) = changed_entity {
            let node = entity_nodes[&entity];
            graph.invalidate(node, self.revision, [])?;
        }
        Ok(spawned)
    }
    pub fn undo(&mut self, world: &mut World, graph: &mut SemanticGraph) -> Result<(), GraphError> {
        let snap = self.undo.pop().ok_or(GraphError::NoUndo)?;
        self.redo.push(Snapshot { world: world.clone(), graph: graph.clone() });
        *world = snap.world; *graph = snap.graph; self.cursor -= 1; self.revision += 1; Ok(())
    }
    pub fn redo(&mut self, world: &mut World, graph: &mut SemanticGraph) -> Result<(), GraphError> {
        let snap = self.redo.pop().ok_or(GraphError::NoRedo)?;
        self.undo.push(Snapshot { world: world.clone(), graph: graph.clone() });
        *world = snap.world; *graph = snap.graph; self.cursor += 1; self.revision += 1; Ok(())
    }

    /// Reconstruct document and graph state by replaying a transaction slice.
    pub fn replay(initial_world: &World, initial_graph: &SemanticGraph, transactions: &[Transaction], entity_nodes: &BTreeMap<EntityId, NodeId>) -> Result<(World, SemanticGraph), GraphError> {
        let mut world = initial_world.clone();
        let mut graph = initial_graph.clone();
        let mut history = History::default();
        for tx in transactions { history.apply(&mut world, &mut graph, tx.clone(), entity_nodes)?; }
        Ok((world, graph))
    }
}

/// Bind a document entity to a graph source node.
pub fn bind_entity(graph: &mut SemanticGraph, entity: EntityId) -> NodeId { graph.add_node(NodeKind::EntitySource(entity)) }

#[cfg(test)]
mod tests {
    use super::*;
    use intent_core::{EntityRecord, SemanticKind};
    #[test]
    fn invalidation_is_downstream_only_and_topologically_ordered() {
        let mut g = SemanticGraph::default();
        let a = g.add_node(NodeKind::LightField); let b = g.add_node(NodeKind::ShadowField); let c = g.add_node(NodeKind::PaintComposite); let unrelated = g.add_node(NodeKind::ClothField);
        g.add_edge(a,b,EdgeKind::Illuminates).unwrap(); g.add_edge(b,c,EdgeKind::Occludes).unwrap();
        assert_eq!(g.invalidate(a, 7, [(1,2)]).unwrap(), 3);
        assert_eq!(g.evaluate_dirty().unwrap(), vec![a,b,c]);
        assert!(!g.node(unrelated).unwrap().dirty);
    }
    #[test]
    fn cycles_are_rejected() {
        let mut g = SemanticGraph::default(); let a=g.add_node(NodeKind::LightField); let b=g.add_node(NodeKind::ShadowField);
        g.add_edge(a,b,EdgeKind::Illuminates).unwrap(); assert_eq!(g.add_edge(b,a,EdgeKind::Occludes), Err(GraphError::Cycle));
    }
    #[test]
    fn history_restores_world_and_graph() {
        let mut world=World::default(); let e=world.spawn(EntityRecord::new("Lamp",SemanticKind::LightSource));
        let mut graph=SemanticGraph::default(); let node=bind_entity(&mut graph,e); let mut h=History::default();
        let initial_world = world.clone();
        let initial_graph = graph.clone();
        let mut bindings=BTreeMap::new(); bindings.insert(e,node);
        let moved=Transform2D { position: intent_core::Vec2 {x: 4.0,y: 2.0}, ..Default::default() };
        h.apply(&mut world,&mut graph,Transaction::SetTransform{entity:e,value:moved},&bindings).unwrap();
        assert_eq!(world.get(e).unwrap().transform,moved);
        h.undo(&mut world,&mut graph).unwrap(); assert_eq!(world.get(e).unwrap().transform,Transform2D::default());
        h.redo(&mut world,&mut graph).unwrap(); assert_eq!(world.get(e).unwrap().transform,moved);
        assert_eq!(h.transactions().len(), 1);
        let (replayed_world, replayed_graph) = History::replay(
            &initial_world, &initial_graph, h.transactions(), &bindings,
        ).unwrap();
        assert_eq!(replayed_world.get(e).unwrap().transform, moved);
        assert_eq!(replayed_graph.node(node).unwrap().revision, graph.node(node).unwrap().revision);
    }
}
