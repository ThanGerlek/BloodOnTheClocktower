# Continuing the scripted policies

The policies are implemented. They cannot play a game until the engine stubs below are filled. This file is only that continuation.

Rules: [GameDef.md](GameDef.md). Process: [SimDef.md](SimDef.md). Types and the belief update: [Representation.md](Representation.md). Rustdoc on each stub is the contract. Do not change signatures.

## Already done

On branch `cursor/script-response-policies`.

- [sim/src/levelk.rs](sim/src/levelk.rs) `Level0`. `Silent`, or announce the queried cell once. Vote is the highest demon credence on that row. The lowest `PlayerId` wins a tie, so the demon votes for themselves. Murder is the living non-demon seat with the highest Good credence. No demon pointer, or no other living seat, means the lowest living id.
- [sim/src/scripts.rs](sim/src/scripts.rs): `Cover`, `Reply`, `DemonSupport`, `Respond`.
- Reads those policies use: `weight`, `positive_support`, `credence`, `is_banned`, `execution_result`, `terminal_score`.

`Respond` scores every approval mask. `VoteGuess::Singleton` assumes the other seats use the Level 0 vote. `VoteGuess::DemonSupport` assumes they approve every seat that is still a demon in their positive support. The guess is the vote attribution. It is not the policy that fills the belief table.

## Leave these as they are

- `LevelK` and `SubmitUntilPublished`. Talk search waits on `update_on_statement`.
- [sim/src/seat.rs](sim/src/seat.rs). `play` takes `engine::SeatSpec` (`true_policy`, `attributed_policy`, and the two levels). `seat::SeatSpec` is the owned policy-or-chooser enum. `play` does not accept it.
- A second belief update. Listeners learn through the likelihood update in Representation section 4, by which policy is attributed. Do not intersect a claim into the table.
- Mixed strategies, particles, and private logs. Representation sections 8 and 9.

## Before seating them

Fill these stubs in order. Stop when `play` completes the six-roster game from Representation section 2 with every seat on `Level0::BroadcastCell`.

1. Cells and `K`: `observation_at`, `partition`, `knows`, `knows_extension`. A message does not shrink `cell_members`.
2. Beliefs: `uniform`, `update_on_statement`, `update_on_tail`, `update_on_execution`, `replay`, `model_failed`, `certain`. Snapshot with the attributed policy. Do not snapshot `LevelK` or `Respond`. Attribute `Level0`.
3. `check_talk`, `utilities`, the tail check, `resolve_broadcast`, `setup_agent`, `play`. The rustdoc on `play` is the contract. Demon execution scores 1. `terminal_score` already does that. `utilities` is still a stub.

Then seat policies through `engine::SeatSpec`. For the table, attribute `Level0::BroadcastCell`. The true policy can be `Cover` or `Respond`.

First matchups:

- Every seat `Level0::BroadcastCell`. The control. Goods can split. The demon votes for themselves.
- Evil seats `Cover`, Good seats `Level0` or `Respond { Singleton }`.
- Every Good seat `Respond { Singleton }`, still attributing `Level0`. They hedge the same pair and the execution ties. Record that. It is the result, not a bug.
- `Respond { DemonSupport }` should break that tie with one seat.

`cargo test --lib scripts levelk` and `cargo test --test signatures` should stay green.
