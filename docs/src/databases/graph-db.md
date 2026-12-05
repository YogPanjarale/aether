# A graph database

Graph databases store things and the relationships between them, and answer questions by following those relationships: which ground stations can reach this satellite in the next six hours, which robots share a charging dock, which components depend on a failed one. This guide sketches a property-graph database in Aether, with compiled queries for application code and a query language for everyone else.

:::note Illustrative
A design sketch, like the other database guides. It has not been built or measured.
:::

## The data model

A **property graph** has nodes and edges, both with a label and properties. Aether describes a graph's shape with schema fields, so properties have types and units and evolve under the [schema compatibility rules](../contracts/schemas.md#evolving-a-schema-safely):

```aether src/model.ae
#graph Fleet {
    node Satellite { norad: UInt32 @ 1, name: String<32> @ 2 }
    node Station   { code: String<8> @ 1, location: GeoPoint @ 2, max_rate: Bitrate @ 3 }
    node Dock      { id: UInt16 @ 1 }

    edge Contact(Satellite -> Station) { start: Timestamp @ 1, end: Timestamp @ 2, elevation: Angle @ 3 }
    edge LinkedTo(Station -> Station)  { latency: Duration @ 1 }
}
```

`#graph` is a [macro](../extending/macros.md) from the database library; it expands to node and edge schemas, typed handles and the indexes the declaration implies.

## Storage

| Structure | Used for | Why |
| --- | --- | --- |
| Compressed sparse rows (CSR) | The bulk of the edges, per label and direction | Neighbours of a node are one contiguous slice: fast to scan and SIMD-friendly |
| Delta lists | Recent writes not yet merged into the CSR | Writes don't rewrite large arrays |
| Property columns | Node and edge properties, one column per property | Filters read only the columns they need (`@layout(soa)`) |
| Write-ahead log | Durability | [`Durable` tokens](../performance/io.md#durability-as-a-type) |

A background task merges deltas into new CSR segments, and readers move to a new segment through an `Arc` swap without ever waiting.

```aether src/storage/csr.ae
@default_alloc(graph_heap)

pub struct Csr {
    offsets: List<UInt64>        // node i's edges are targets[offsets[i]..offsets[i + 1]]
    targets: List<NodeId>
    edge_ids: List<EdgeId>
}

extend Csr {
    pub fn neighbours(&self, n: NodeId) -> &[NodeId] from self {
        let i = n.index()
        &self.targets[self.offsets[i] as Size .. self.offsets[i + 1] as Size]
    }
}
```

## Compiled queries

Application code written in Aether can use queries compiled together with the program. `#match` uses a Cypher-like pattern syntax; the macro checks labels and properties against the `Fleet` declaration and generates traversal code, so a misspelt property is a build error and there is no query parsing at run time.

```aether
let window = (now, now + 6 h)

let passes = #match fleet {
    (s: Satellite { norad: 25544 }) -[c: Contact]-> (g: Station)
    where c.start >= window.0 and c.end <= window.1 and c.elevation > 10.0 deg
    return g.code, c.start, c.end
    order by c.start
}
```

Units take part here as everywhere: comparing `c.elevation` with `10.0 deg` is checked, and comparing it with `10.0 m` is a compile error.

## The query language

Users and tools outside the program send queries as text. The server parses them, plans them against the same schema, and runs them on a vectorised engine: operators pass batches of a few thousand rows, using SIMD for filters and bitsets for set operations. The language is a subset of openCypher, the most widely known graph query language, with GQL (the ISO graph query standard) as a later goal.

```text
MATCH (s:Satellite {norad: 25544})-[c:Contact]->(g:Station)
WHERE c.elevation > 10.0
RETURN g.code, c.start ORDER BY c.start
```

## Parallel traversal

Whole-graph algorithms such as breadth-first search, shortest paths, connected components and PageRank run frontier by frontier, with each frontier processed in parallel:

```aether
fn bfs(g: &Csr, from: NodeId, visited: &AtomicBitSet) -> List<UInt32> uses alloc(graph_heap) {
    var depth = List.filled_in(graph_heap, g.node_count(), UInt32.MAX)
    var frontier = List.from_in(graph_heap, [from])
    depth[from.index()] = 0
    var level = 0
    while not frontier.is_empty() {
        level += 1
        let next = frontier.par_iter()
            .flat_map(|n| g.neighbours(n).iter())
            .filter(|m| visited.set_if_clear(m.index(), .AcqRel))     // claim each node once
            .collect_in(graph_heap)
        for m in next.iter() { depth[m.index()] = level }
        frontier = next
    }
    depth
}
```

`set_if_clear` is an atomic test-and-set, so two workers that reach the same node in one step agree on which of them claims it, and the [compiler checks](../performance/parallelism.md#send-and-share) that nothing else in the loop is shared mutably.

## What it takes

| Part | Rough effort, once the language supports it |
| --- | --- |
| `graph` declarations, typed handles | 3–5 person-weeks |
| Storage: CSR segments, deltas, property columns, WAL, recovery | 10–16 person-weeks |
| `#match` compiled queries | 6–10 person-weeks |
| openCypher subset: parser, planner, vectorised operators | 14–22 person-weeks |
| Graph algorithms library | 4–8 person-weeks |
| Network protocol, client libraries, browser visualiser | 6–10 person-weeks |
| Testing: query correctness against a reference, crash recovery | 6–10 person-weeks |
| **Total for a usable first version** | **49–81 person-weeks** |

The query language is the largest piece. Starting with compiled `#match` queries only, and adding text queries later, gives a useful embedded graph library in about a third of the time.
