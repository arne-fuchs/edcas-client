# edcas-common

Shared types for the [EDCAS](https://edcas.de) workspace — *Elite Dangerous
Commander Assistant System*. This crate has no binary; it is the common vocabulary that the client,
server and web app all speak so their wire formats can never drift apart, plus the
game knowledge more than one of them needs.

It is consumed as a path dependency by [`edcas-client`](../client),
[`edcas-server`](../server) and [`edcas-web`](../web).

## What's in it

- **`api`** — the request and response types for the edcas REST API
  (`SystemResponse`, `BodyResponse`, `StationResponse`, `FactionResponse`,
  trade-route/commodity types, `DatabaseStatsResponse`, `SystemTickResponse`,
  `ClientVersionResponse`, the search/query parameter structs, …). The server
  serialises them, the client and web app deserialise them — one definition, both
  ends.
- **`journal`** — strongly-typed models for the Elite Dangerous journal / EDDN
  message bodies the pipeline cares about, grouped by domain:
  `travel` (FSDJump, Location, CarrierJump), `scan`, `station` (Docked, market /
  outfitting / shipyard), `ship` (Loadout), `broker` (material and technology trades),
  `colonisation`, and shared `types`; `privacy` decides what of an entry may leave the
  player's computer. `JournalEvent`
  parses a raw EDDN-format message into the right typed variant.
- **Game knowledge shared by client and web** — `exobiology` (which species a
  body can carry, from `data/exobiology.json`, built by `scripts/exobiology/`),
  `exploration` (credit-value estimates for scans), `codex` (region and entry
  names, the codex page families), `engineering`, `ship_builds`, `material_exchange`
  (blueprints and their cost, what others fit, material trades), `tech_broker`,
  `material_trader`, `station_service` (who sells or offers what), `names` (game codes as
  the names players see), `system_address` (what a system address says
  about its position), plus the helpers `format` (display formatting) and `tree`
  (parent→child body trees).

## Why a separate crate

The journal types are needed by both the **server** (to ingest EDDN + uploaded
events) and the **client** (to read the player's journal and build EDDN uploads),
and the API types are needed by everything that talks to the REST API. Keeping
them here means a schema change is made once and the compiler enforces it across
all three consumers.

Everything is `serde`-(de)serialisable; many types also derive `PartialEq`/`Clone`
so they can be used directly as Dioxus component props in `edcas-web`.
