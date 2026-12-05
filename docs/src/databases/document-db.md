# A Firebase-style document database

Firebase's Firestore made two ideas popular: documents grouped in collections, and **live queries** that push every change to subscribed clients, including browsers that keep working offline. This guide sketches such a database in Aether. The server runs on the `native` profile; the client library runs in the browser as WebAssembly and shares its query engine with the server.

:::note Illustrative
As with the [Redis-like store](kv-store.md), this is a design sketch to show the language is up to the job. Nothing here has been built or measured.
:::

## The shape of the system

```text
  browser (wasm-browser)                        server (native)
┌───────────────────────────┐   WebSocket   ┌────────────────────────────────────┐
│ app ── client library ────┼──────────────▶│ sessions ──▶ query engine ◀── indexes│
│        local cache        │◀──────────────┼── change feed ◀── WAL ◀── writes     │
│        (IndexedDB)        │   snapshots   │        storage: B-tree on pages    │
└───────────────────────────┘   + diffs     └────────────────────────────────────┘
               └──────── shared: document model, query matcher, rules ─────────┘
```

The shared part is the point. The browser decides which cached documents match a query with exactly the code the server uses, so the offline view and the server's answer cannot disagree.

## Documents

Documents are schemaless by default, as in Firestore, and typed where you want them to be.

```aether src/doc/value.ae
pub enum Value {
    Null
    Bool(Bool)
    Int(Int64)
    Float(Float64)
    Text(Text)
    Bytes(Bytes)
    Time(Timestamp)
    Ref(DocPath)
    Array(List<Value>)
    Map(BTreeMap<Text, Value>)
}
```

An application that wants types declares a [schema](../contracts/schemas.md) and derives the conversion. The same declaration then checks writes on the server and gives the browser typed access:

```aether
@derive(Doc)
schema Mission {
    name: String<64>                @ 1
    status: MissionStatus           @ 2
    launch: Timestamp               @ 3
    owner: DocPath                  @ 4
}

pub const MISSIONS: Collection<Mission> = collection"missions"
```

## Live queries

The client API reads like Firestore's:

```aether
let active = db.query(MISSIONS)
    .filter(#where(m => m.status == MissionStatus.Active and m.launch > now))
    .order_by(Mission.launch)
    .limit(20)

var live = active.listen().await?
while let Some(change) = live.next().await {
    match change {
        .Added(doc) => list.insert(doc)
        .Modified(doc) => list.update(doc)
        .Removed(id) => list.remove(id)
    }
}
```

`#where` is a [macro](../extending/macros.md) that checks the filter against `Mission`'s fields at compile time and turns it into a query plan that both the server and the client can evaluate. Asking for an index the database doesn't have is caught when the query is built, with the index definition you need.

On the server, each live query becomes a subscription:

1. The first response is a **snapshot**: every matching document, read at one consistent version.
2. Every committed write is checked against the active subscriptions on its collection. Subscriptions are indexed by collection and by the equality fields in their filters, so a write is compared only with queries it could possibly affect.
3. Matching changes go out as **diffs** with a resume token. A client that reconnects sends its token and receives only what it missed.

```aether src/server/feed.ae
async fn fan_out(commit: &Commit, subs: &SubscriptionIndex) uses await, net {
    for sub in subs.candidates(&commit.collection, &commit.changed_fields) {
        let before = sub.query.matches(&commit.old)
        let after = sub.query.matches(&commit.new)
        let change = match (before, after) {
            (false, true) => Change.Added(commit.new.clone())
            (true, true) => Change.Modified(commit.new.clone())
            (true, false) => Change.Removed(commit.id)
            (false, false) => continue
        }
        if let Err(Full(_)) = sub.session.tx.try_send(change) {
            sub.session.mark_lagging()        // client resyncs from its resume token
        }
    }
}
```

Every session has a bounded outgoing queue. A slow client that falls behind is marked as lagging and later resynchronised from its resume token, so one bad connection cannot make the server buffer without limit.

## Security rules as pure functions

Firestore has its own rules language. In Aether, rules are ordinary functions, and the [effect system](../memory/effects.md) proves the property that matters most: a rule cannot perform I/O, allocate unboundedly or have side effects, because its signature has no `uses` clause.

```aether src/rules.ae
pub fn can_write(auth: &Auth, path: &DocPath, old: Option<&Mission>, new: &Mission) -> Bool {
    auth.is_signed_in()
        and new.owner == auth.user_path()
        and old.map_or(true, |o| o.owner == new.owner)     // ownership cannot be transferred
}
```

Because rules are pure Aether, they are unit-testable with `aether test`, and the browser client can evaluate them locally to reject a write before sending it.

## Storage and transactions

| Part | Design | Aether features it uses |
| --- | --- | --- |
| Write-ahead log | Group commit; a write is acknowledged only with a `Durable` token | [Durability as a type](../performance/io.md#durability-as-a-type) |
| Documents | A B-tree keyed by path, on a buffer pool with direct I/O | `BufferPool`, `AlignedBuf`, `unsafe` confined to the page layer |
| Consistency | Multi-version concurrency control: readers see a snapshot at a version; writers never block readers | `Arc` snapshots, epoch-based reclamation from `sync` |
| Indexes | Secondary B-trees per indexed field, updated in the same transaction | Schemas for index definitions |
| Concurrency | Work-stealing executor for sessions; a single writer per collection shard | [Executors](../performance/parallelism.md#async-on-many-cores) |

## Offline in the browser

The client library caches documents in IndexedDB and applies local writes immediately, so the interface responds before the server does. Pending writes are replayed when the connection returns, and the server's answer replaces the local guess. All of this runs inside the browser's event loop, where the compiler [forbids blocking](../networking/webassembly.md#why-block-is-forbidden-in-the-browser), so the sync logic cannot freeze the page.

## What it takes

| Part | Rough effort, once the language supports it |
| --- | --- |
| Document model, paths, encoding, typed conversion | 4–6 person-weeks |
| Storage: WAL, B-tree, buffer pool, MVCC, recovery | 12–20 person-weeks |
| Query engine, `#where`, indexes and index planning | 8–12 person-weeks |
| Live queries: subscription index, snapshots, diffs, resume tokens | 6–10 person-weeks |
| Rules, authentication integration | 3–5 person-weeks |
| Browser client: cache, offline writes, sync | 8–12 person-weeks |
| Testing: crash recovery, fuzzing, consistency checking | 6–10 person-weeks |
| **Total for a usable first version** | **47–75 person-weeks**, about a year for one engineer or 4–6 months for three |

Storage engines are where databases earn or lose trust, and the estimate is weighted accordingly. Replication and multi-region operation are separate, larger projects.
