// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of asc.util.graph (Algorithms, DependencyGraph, Graph, Vertex, Edge, Visitor)
//!
//! Owner: WP K (with F5). The dependency graph and the BFS topological sort
//! that ScriptCompiler (file order) and FlowAnalyzer (`sortClassDefinitions`,
//! on both the main and the imported program) use. It lives in asc_sema, not
//! asc_compiler, because FlowAnalyzer needs it (HELLO_PATH.md §6).
//! `ScriptCompiler.Pair` (`hashCode = ((17 + i) * 17) + where`,
//! ScriptCompiler.java:1034), which seeds the graph through a
//! `JavaHashSet<Pair>`, stays with the driver in `asc_compiler::script`.
//!
//! ORDERING: mirrors asc.util.graph `Graph.addVertex` (ids in creation order)
//! and `Algorithms.topologicalSort` (queue seeded by ascending id, successors
//! in edge-creation order); do not reorder.
//!
//! What the Java containers decide (PORTING.md §1 #58–#64):
//! - `Graph.vertices` (`HashSet<Vertex>`, String-hashed) is only used to fill
//!   an array indexed by `Vertex.id`, so a `Vec` indexed by id is exact.
//! - `Vertex.incidentEdges` (`HashSet<Edge>`, identity-hashed because every
//!   edge weight is `null`) is only counted (`inDegrees`): every `addEdge`
//!   counts, duplicates included (an identity-hashed set keeps two equal
//!   edges unless they happen to collide, so Java's count is the edge count
//!   up to a JVM-dependent collision; NONDET-IN-JAVA).
//! - `emanatingEdges`, `predecessors`, `Graph.edges` and `root` are never
//!   read in scope and are dropped. `Vertex.successors` is an `ArrayList`.
//! - `DependencyGraph.map`/`vertices` are lookup only (`LookupMap`).

use crate::idx::LookupMap;

/// `Vertex<String>`: a graph node named by its weight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vertex {
    /// `weight` (the key: a file path or a class name).
    pub weight: String,
    /// `id`: the creation index in its graph (`Graph.counter`).
    pub id: usize,
    /// `incidentEdges.size()` (see the module docs).
    in_degree: usize,
    /// `successors` (heads of the edges leaving this vertex, in order).
    successors: Vec<usize>,
}

impl Vertex {
    // java: Vertex.java:28 Vertex(W)
    fn new(weight: String) -> Self {
        Vertex {
            weight,
            id: 0,
            in_degree: 0,
            successors: Vec::new(),
        }
    }

    /// The vertices this one is a tail of an edge to, in edge order.
    // java: Vertex.java:97 getSuccessors()
    pub fn get_successors(&self) -> &[usize] {
        &self.successors
    }

    // java: Vertex.java:102 inDegrees()
    pub fn in_degrees(&self) -> usize {
        self.in_degree
    }
}

/// `Graph<String, Object>`: vertices addressed by their id.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    /// `vertices`, indexed by `Vertex.id` (= insertion order).
    vertices: Vec<Vertex>,
}

impl Graph {
    // java: Graph.java:26 Graph()
    pub fn new() -> Self {
        Self::default()
    }

    // java: Graph.java:42 getVertices()
    pub fn get_vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// Adds a vertex and returns its id (`v.id = counter++`).
    // java: Graph.java:52 addVertex(Vertex)
    pub fn add_vertex(&mut self, weight: String) -> usize {
        let mut v = Vertex::new(weight);
        v.id = self.vertices.len();
        self.vertices.push(v);
        self.vertices.len() - 1
    }

    /// `addEdge(new Edge(tail, head, null))`: the `Edge` constructor links the
    /// two vertices (`addSuccessor`, `addIncidentEdge`), `addEdge` records it.
    // java: Edge.java:24 Edge(Vertex,Vertex,W) + Graph.java:62 addEdge(Edge)
    pub fn add_edge(&mut self, tail: usize, head: usize) {
        self.vertices[tail].successors.push(head);
        self.vertices[head].in_degree += 1;
    }
}

/// `DependencyGraph<T>`: a [`Graph`] whose vertices are named, plus a
/// side map from name to a payload (`put`/`get`).
#[derive(Clone, Debug)]
pub struct DependencyGraph<T> {
    graph: Graph,
    /// `map` (lookup only)
    map: LookupMap<String, T>,
    /// `vertices`: vertex id by weight (lookup only)
    vertices: LookupMap<String, usize>,
}

impl<T> Default for DependencyGraph<T> {
    // java: n/a — same as DependencyGraph::new
    fn default() -> Self {
        Self::new()
    }
}

impl<T> DependencyGraph<T> {
    // java: DependencyGraph.java:26 DependencyGraph()
    pub fn new() -> Self {
        DependencyGraph {
            graph: Graph::new(),
            map: LookupMap::new(),
            vertices: LookupMap::new(),
        }
    }

    // java: DependencyGraph.java:37 put(String,T)
    pub fn put(&mut self, key: &str, value: T) {
        self.map.insert(key.to_owned(), value);
    }

    // java: DependencyGraph.java:42 get(String)
    pub fn get(&self, key: &str) -> Option<&T> {
        self.map.get(key)
    }

    // java: DependencyGraph.java:47 remove(String)
    pub fn remove(&mut self, key: &str) -> Option<T> {
        self.map.remove(key)
    }

    // java: DependencyGraph.java:57 size()
    pub fn size(&self) -> usize {
        self.map.len()
    }

    // java: DependencyGraph.java:62 containsKey(String)
    pub fn contains_key(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    // java: DependencyGraph.java:67 containsVertex(String)
    pub fn contains_vertex(&self, key: &str) -> bool {
        self.vertices.contains_key(key)
    }

    /// Adds a vertex named `weight` and returns its id.
    ///
    /// Callers check [`contains_vertex`](Self::contains_vertex) first, as
    /// both Java callers do. A second vertex with the same weight would be
    /// dropped by Java's `HashSet<Vertex>` while still consuming an id, which
    /// makes `topologicalSort` index out of bounds; here it is an ICE.
    // java: DependencyGraph.java:74 addVertex(Vertex)
    pub fn add_vertex(&mut self, weight: &str) -> usize {
        assert!(
            !self.vertices.contains_key(weight),
            "asc: DependencyGraph.addVertex of an existing vertex {weight:?}"
        );
        let id = self.graph.add_vertex(weight.to_owned());
        self.vertices.insert(weight.to_owned(), id);
        id
    }

    /// `name` depends on `dep`: an edge `dep → name`, creating either vertex
    /// (head first) if it does not exist yet. The creation order decides the
    /// ids and therefore the sort (PORTING.md §1.2).
    // java: DependencyGraph.java:80 addDependency(String,String)
    pub fn add_dependency(&mut self, name: &str, dep: &str) {
        let head = match self.vertices.get(name) {
            Some(&h) => h,
            None => self.add_vertex(name),
        };
        let tail = match self.vertices.get(dep) {
            Some(&t) => t,
            None => self.add_vertex(dep),
        };
        self.graph.add_edge(tail, head);
    }

    /// The underlying graph.
    // java: n/a — DependencyGraph extends Graph
    pub fn graph(&self) -> &Graph {
        &self.graph
    }
}

/// Kahn's algorithm, breadth first: the queue is seeded with every vertex of
/// in-degree 0 by ascending id, and a head joins the queue when its last
/// incoming edge is consumed. `visit` gets each vertex in sort order;
/// vertices on a cycle are never visited.
// java: Algorithms.java:27 topologicalSort(Graph,Visitor)
pub fn topological_sort(g: &Graph, mut visit: impl FnMut(&Vertex)) {
    let vertices = g.get_vertices();
    let mut in_degree: Vec<usize> = vertices.iter().map(Vertex::in_degrees).collect();
    let mut queue: std::collections::VecDeque<usize> =
        (0..vertices.len()).filter(|&i| in_degree[i] == 0).collect();
    while let Some(v) = queue.pop_front() {
        visit(&vertices[v]);
        for &head in vertices[v].get_successors() {
            in_degree[head] -= 1;
            if in_degree[head] == 0 {
                queue.push_back(head);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted<T>(g: &DependencyGraph<T>) -> Vec<String> {
        let mut out = Vec::new();
        topological_sort(g.graph(), |v| out.push(v.weight.clone()));
        out
    }

    #[test]
    fn dependencies_come_first_and_ties_go_by_creation_order() {
        let mut g = DependencyGraph::<i32>::new();
        // "a" depends on "c" and "b" (created in that order), "b" on "c".
        g.add_vertex("a");
        g.add_dependency("a", "c");
        g.add_dependency("a", "b");
        g.add_dependency("b", "c");
        g.add_vertex("d");
        // Seeds by id: c (1), d (3); c releases b, then b releases a.
        assert_eq!(sorted(&g), ["c", "d", "b", "a"]);
        assert_eq!(g.graph().get_vertices()[0].in_degrees(), 2);
    }

    #[test]
    fn seeds_are_taken_by_ascending_id() {
        let mut g = DependencyGraph::<i32>::new();
        g.add_dependency("x", "z");
        g.add_dependency("x", "y");
        // ids: x=0, z=1, y=2; both z and y are roots, z first.
        assert_eq!(sorted(&g), ["z", "y", "x"]);
    }

    #[test]
    fn duplicate_edges_count_twice() {
        let mut g = DependencyGraph::<i32>::new();
        g.add_dependency("a", "b");
        g.add_dependency("a", "b");
        assert_eq!(g.graph().get_vertices()[0].in_degrees(), 2);
        assert_eq!(sorted(&g), ["b", "a"]);
    }

    #[test]
    fn cycles_are_left_out() {
        let mut g = DependencyGraph::<i32>::new();
        g.add_dependency("a", "b");
        g.add_dependency("b", "a");
        g.add_vertex("c");
        assert_eq!(sorted(&g), ["c"]);
    }

    #[test]
    fn the_side_map_is_independent_of_the_vertices() {
        let mut g = DependencyGraph::new();
        g.put("Foo", 1);
        g.put("Foo", 2);
        assert_eq!((g.get("Foo"), g.size()), (Some(&2), 1));
        assert!(g.contains_key("Foo") && !g.contains_vertex("Foo"));
        assert_eq!(g.remove("Foo"), Some(2));
    }
}
