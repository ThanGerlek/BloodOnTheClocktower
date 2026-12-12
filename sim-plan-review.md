# Review of the Rust BotC simulator plan

Reviewed the current text of `rust_botc_simulator_275d0dfa.plan.md` against `Representation.md` and `SimDef.md`. The plan file was not edited. This note is the list of mismatches, holes, and the reading an implementation should follow.

The current plan already includes the prefix/tail split, the per-roster tail likelihood, separate `K` and `C` operators, `C_j` claims, and an acceptance check that the closing silence is not a stored transcript entry. Those passages are what this review is about. A few of them still disagree with the definitions or with each other.

## What already matches

These are easy to "correct" into something the definitions forbid. They should stay as written.

- Roster draw is uniform. A broadcast is one uniform draw among players who submitted a message that round. A private submission is stored in `round_log` and banned only if it is the one published. Another player may still broadcast the same subset. Silence is always legal.
- The stored transcript is the finite prefix through the last broadcast, including silences that occurred before that broadcast. The infinite tail is not a list of `Silence` values and not a single stand-in `Silence`. A stage cap sits in the driver, is not a field of `Engine` or `Agent`, and a play that hits it has not completed.
- Execution is a unique strict plurality and `tally * 2 >= N`. That is the integer form of SimDef's `v(j) >= N/2` (threshold 3 when `N = 5`, 2 when `N = 4`). Ballots are arbitrary subsets of the players. Only `executed` is published.
- Phase 3 runs exactly when the executed player is not the demon, including when nobody was executed. The demon must choose from the living set after that removal, so the target is distinct from the executed player. The demon themself is still in that set, so choosing themself is legal. Score `0` is the strict living-Evil majority after the murder, not before it and not on a tie. A tie uses the living-Good proportion, which is `1/2`. Demon execution ends the play at score `1` with no murder. Utility is `score` for Good and `1 - score` for Evil, dead seats included, by character alignment.
- Cells are the observation partition. Setup hands each agent the observation triple only. The agent finds its cell by matching `cell_obs`. `cell_members` stays the hard-knowledge set. Weights live in a separate `N · R` table, uniform on each cell at the empty transcript (`1/|cell|` on its members). A public statement snapshots every cell's action, then adds `log L(b | k)` from Representation section 4, drops likelihood 0, and renormalizes inside the cell. An all-zero cell is kept unchanged and marked as a model failure.
- `K_i φ` is `cell ⊆ φ` and does not read weights. `C_i φ` is positive support `⊆ φ`. Stacks may mix the operators. `[[C_i φ]]` is recomputed when the table changes. Credence and expected credence are separate queries. The section 2 figures the plan quotes are right: at roster 3 the cells are `{2, 3}`, `{3}`, and `{3, 5}`, and `K_P1 K_P3 (roster ∉ {2})` is false while `K_P3 (roster ∉ {2})` is true.
- Claim compilation matches section 5, including `C_j φ`. Equal bitsets are one `SetId`, bans compare ids, and the engine still accepts a `SetId` that did not come from the claim language. Level `k` attributes level `k-1`. The same policy function runs on the true row and on a counterfactual row.
- Sections 8's mixed strategies and private randomness, section 9's particles, message syntax tags, and the common-knowledge connected component are explicit deferrals. The section 2 nested-knowledge test really is only cell-subset tests. Deferring the connected component does not weaken that test.

## Contradictions

### 1. Entering execution is guarded by the wrong quantifier

Step 2 says to enter execution when the tail likelihood is 1, meaning: on every roster the attributed strategies still allow, those strategies stay silent on every longer silent extension.

Step 3 then says that entering execution applies a per-roster tail likelihood that is 0 at some rosters. Those two sentences cannot both be the phase rule.

SimDef's true play reaches its tail because the players who are actually acting eventually produce only silence. Representation section 4 defines the tail likelihood at each roster `k` as an update weight: 1 if the strategies at `k` would stay silent on every longer extension, 0 if some extension would broadcast. That weight is applied as execution is entered. It is allowed to be 0, and those rosters are dropped by the update. Requiring it to be 1 everywhere before entry means the update that would drop them never runs.

Step 2 also says this check happens with no beliefs yet. "Rosters the attributed strategies still allow" is positive support. It does not exist until step 3. Model-failure cells make the quantifier worse: section 4 restores their pre-update weights so the failure stays visible, and those restored rosters can look "still allowed" forever. A universal check over them drives the play into the stage cap, which the plan correctly treats as not completed.

The first all-silence round is the right stop rule only for the scripted policies in step 2, and only because those policies ignore both silent-run length and the table. The same sentence then replaces that shortcut with the universal tail condition. For any policy that reads the table, a `Silence` update changes weights and can change the next action, so one silent round does not establish the tail even when the policy ignores the run length as a transcript feature.

Implementation requirement:

- Stop the true play when the policies of the occupied cells return silence on every longer silent extension of the working transcript. Call those policies forward. Do not quantify over counterfactual rosters.
- For the scripted policies that ignore run length and the table, the first all-silence round is that check.
- On entry, apply the section 4 tail update per roster, including the 0s. Do not wait until every live or restored roster already has likelihood 1.
- A table-dependent policy must be re-evaluated after each hypothetical `Silence` update inside that check. "Ignores silent-run length" does not by itself close the tail.

### 2. The tail can be updated as ordinary silences before it is recognized

The plan keeps a working transcript that includes the current silent run, and it says the tail update is a different object from appending a `Silence`. It never says when the cell table consumes a silence.

If each working silence is applied immediately with the section 4 `Silence` likelihood, the opening of the tail has already been used as one or more ordinary statements by the time the stop rule fires. Representation's tail likelihood is one update for the whole infinite tail, not a `Silence` update per trailing stage. Intervening silences, the ones that are later followed by a broadcast, are the statements that use the ordinary `Silence` likelihood.

Implementation requirement:

- Keep trailing silences in the working view only. Strategies may condition on that run length.
- If a later round broadcasts, commit those silences into the stored prefix and apply one ordinary `Silence` update per committed silence, in order.
- If the true policies are instead in the tail, drop the trailing run from the stored transcript and apply one tail update. Do not also apply those stages as `Silence`.
- Replay is: stored prefix (each `Said` and each intervening `Silence`), then one tail update, then votes. The agent's deliberation input is the working view. The completed-play record and the rebuild input are the prefix plus the tail update.

### 3. The policy tuple and the observation paragraph describe different inputs

The shape section says a policy reads `(table, transcript, me, cell)`.

The information-limits paragraph says talk sees the player's own past submissions, vote sees the completed transcript, and murder sees the execution result and the demon's own ballot.

The opening line says the engine never hands an agent the unpublished submissions.

SimDef puts the acting player's own earlier actions in every observation, including messages that were submitted and not broadcast, and it gives the demon the execution result and the ballot that demon actually cast. Other players' unpublished submissions, other ballots, the roster id, and the murder target stay hidden. Representation section 6 then narrows pure strategies: own past actions are implied by the cell and the transcript, the demon's ballot is recovered from the cell, and `Agent` does not store a second copy. The murder decision still happens after `executed` is published. `executed` is not a function of `(table, transcript, me, cell)` until the execution update has run, and the legal murder set is `P` minus that result.

Implementation requirement, for the pure strategies this plan actually ships:

- Talk and vote read `(table, transcript, me, cell)` plus the public `StaticGame`. Own past submissions are recovered by replaying the pure policy. They are not read out of `round_log`.
- The vote table is the table after the tail update. The vote transcript is the completed transcript: stored prefix, tail established.
- Murder reads that same tuple, the published execution result, and `votes[demon]` only. Legal targets are the living set after removing the executed player.
- The engine does not pass the roster id, `round_log`, any other ballot, or the murder target. "Never hand over the unpublished submissions" should mean other players' submissions. The acting player's own history is implied, not a copy of the log.
- State that this reduction is valid because policies are pure functions of the cell table. A policy that takes the private log as an extra argument is the section 8 case the plan defers.

### 4. `StaticGame` cannot be immutable and also intern runtime messages

The shape section makes `StaticGame` immutable and puts the interned bitset pool inside it. Step 4 compiles claims during play, and the engine accepts any `SetId`. A new bitset needs a new id. An immutable pool cannot issue one.

`C_j φ` makes this time-dependent. Its bitset is compiled against the current table. `[[C_i φ]]` changes when the table changes. A published message keeps the `SetId` it had at publication. A later recompilation that denotes a different set is a different message and is not already banned. Representation section 5 bans the extension, not the formula text.

Implementation requirement:

- Characters, the roster table, derived columns, predicates, and the cell partition stay immutable.
- The `SetId` pool is content-addressed and append-only for the life of the play. Cell bitsets and predicate bitsets are interned into that same pool, because "broadcast my cell" is a message.
- Compiling a `C` claim reads the current table. The transcript stores the resulting `SetId` and does not rewrite it on later updates.
- Complement is relative to the URS. Unused bits above `R` in the last `u64` stay clear, or interned equality breaks.

### 5. Predicate formulas omit demon-hood

Step 1 compiles predicates from formulas over seats and alignments. Representation section 1 compiles formulas over seats, alignments, and demon-hood. In the six-roster example, `Y`'s predicate is "player 1 is the demon." There the only Evil character is the demon, so "P1 is Evil" happens to name the same bitset. The four-seat slice is the case where that coincidence dies: `E` is Evil and not the demon, so alignment and demon-hood are different formulas. The enumerator is supposed to build games of that kind.

Implementation requirement: the load-time formula language includes demon-hood. The hand-built `Y` bitset is the rosters whose first seat is `D`. With `PlayerId = 0 .. N-1`, that seat is `PlayerId(0)`, which the note calls P1.

### 6. Level-0 murder is not specified, and the vote rule as copied will suicide

Section 6 names three level-0 policies: stay silent, broadcast one's own cell, and vote for the seat with the greatest weight on "this seat is the demon." It does not name a murder policy. The plan adds one: "the demon's level-0 murder picks a living player by the same row."

On the demon's cell the demon pointer is constant, so the greatest demon-weight is the demon themself. Using the vote rule as the murder rule selects that seat. Suicide is legal. It is not a defined policy, and "by the same row" does not say which living player is chosen.

The vote rule has the same hole on ties. A pure strategy has exactly one action. A random tie-break is a mixed strategy, which this plan excludes. The same is true of expected-utility ties at level `k`.

Implementation requirement:

- Give level-0 murder an explicit pure function. Do not reuse the vote argmax unless self-murder is the intended policy.
- Break every argmax by a fixed total order (lowest `PlayerId`, or a fixed claim order). Document it. The ground-truth notes do not pick one; an implementation has to, or the policy is not pure.
- "Broadcast one's own cell" means the cell of the row being queried. On a counterfactual row that is not the true agent's cell.

### 7. "Section 8 is out" and step 4 store the section 8 model

The overview drops sections 8 and 9. Step 4 stores the level each agent attributes so a run can compare that agent's table with what the others actually believe. That comparison is the "Private strategy models" paragraph of section 8. Level-k attribution itself is section 6 and stays in scope: true agents may sit at different levels, and `i`'s table matches `j`'s table only when `i` attributes the strategy `j` is running.

Implementation requirement: keep the stored level and the two-table comparison. Narrow the overview so the exclusion is mixed strategies, private randomness, strategies that read the private log, particles, and syntax tags. The level field is the piece of section 8 the plan is actually building. As written, the overview and step 4 assign that field both out and in.

## Holes that will be filled wrongly if left open

### Observation triple

The plan never states the three fields. Build them as in section 2:

- `character = char_of[k][i]`
- `predicate_holds` = bit `k` of that character's predicate
- `demon_player = demon_of[k]` when `align_of[k][i]` is Evil, and `None` when the seat is Good

A Good seat stays `None` even when the rest of the triple determines the demon. Inference belongs to the cell. The four-seat slice tests the Evil side of this rule only.

### Cell membership is invariant under claims

A message, true or false, does not change `cell_members`. Section 4 drops weight. It does not shrink the cell. The section 2 test is false if `M = {2}` is intersected into the cells: `K` is evaluated on the original cells `{2, 3}`, `{3}`, and `{3, 5}`. Those facts are true with no strategy model and no weight update. `C` after an update is a different test and is not what section 2 is checking.

### Order of belief updates and decisions

Use this order. The plan lists the updates and the phase rules separately, so this joint order is not stated.

1. For each committed prefix statement, snapshot actions, apply `log L`, drop zeros, renormalize.
2. Apply the tail update the same way, with the tail likelihood, not the `Silence` likelihood.
3. Read ballots from the post-tail table. Snapshot them.
4. Compute `executed`. Publish only that.
5. Update the table on `executed`: likelihood 1 where the snapshotted ballots produce that result, otherwise 0. Several ballot vectors can share the result and stay in one public cell. This public update is the same for the demon's row. Do not also filter that row by the demon's ballot. Under a pure strategy that conditioning does not split the cell, and a second filter is a second update the notes do not ask for.
6. If the executed player is the demon, clear that player's bit in `alive`, set `murdered` to none, set score `1`, and stop. Skipping the `alive` update makes the SimDef play record wrong even though the score is right.
7. Otherwise clear the executed player's bit if there is one, then ask the demon to murder from the resulting living set, using the post-execution table.
8. Apply the score rules to that living set.

The execution sweep snapshots ballots before weights move, same as the statement sweep. "Drop" a roster by setting its weight to 0 inside the `N · R` array. Keep the index. On model failure, restore the pre-statement weights of that cell, which means the sweep must still have them.

`log L` for a broadcast is `log(1/|S(k)|)` when the drawn speaker's snapshotted action is `Say(m)`, `0` when `b` is `Silence` and `S(k)` is empty, and absent (the roster is dropped) otherwise. Adding `log 0` as a float and then renormalizing is not that rule. Likelihood `1` in place of `1/|S(k)|` is not that rule. Updating only the speaker's cell is not that rule.

### Legal actions the engine must enforce

The plan bans a broadcast `(player, SetId)` and tells level-k to pick a legal action. It does not say what the engine does with an illegal return.

- Talk: `Silence`, or a `SetId` not yet published for that player. A previous undrawn submission of the same set is still legal.
- Vote: any subset of `P`, including empty, `{i}`, and `P`.
- Murder: one player in the post-execution living set.

An illegal murder target is not a no-op that leaves the living set unchanged. SimDef's legal set is `L`, and the current plan correctly stopped saying otherwise. The interface should offer only legal actions, and an illegal return should make the play ill-formed.

"Always name a fixed set" is not a legal scripted policy after that set has been broadcast. The script that locks the phase rules submits the set until it is published, then stays silent.

### Score invariants the formula assumes

SimDef gets a positive denominator from `N ≥ 3` and at most two deaths. The plan uses "living Good over living players" and never states those invariants.

- Reject `N < 3`.
- A demon character is Evil. Names are unique. The enumerator builds injections of a pool of size `C` into labeled seats (`C! / (C-N)!` before the filters), then keeps rows with exactly one demon and Good count at least Evil count. A permutation of a fixed list of length `N` misses every game with `C > N`.
- Phase 3 happens exactly when the demon is still alive. The players who die are the executed player, if any, and the murder target, if phase 3 happens.
- Do not apply the Evil-majority score after execution and before murder. Execution can already have left Evil ahead; the demon still murders, and that murder can change the score.
- `executed = None` is not a player and is not a dead demon. Player id 0 is a live seat in that case.

### What a finished play contains

SimDef's play record includes the completed public transcript, every deliberation action (including undrawn ones), every ballot, the execution result, the murder target if phase 3 occurred, the final living set, `S`, and each utility.

The representation stores the tail by denoting it. The record should contain the finite prefix, a marker that the tail was established, `round_log`, the ballot vector, `executed`, `murdered` or none, `alive`, `score`, and the utilities. An empty prefix plus an established tail is a completed all-silence game. An empty prefix without that marker is the stage cap, which is not a completed play. Those two records have to be different.

Batch "transcript lengths" should be the stored prefix length: intervening silences included, tail excluded. Counting the closing silence as one event invents the transcript entry the acceptance test forbids.

### Level-k search

Message choice follows Representation section 4. Hold the acting player's candidate fixed. At each roster `k` in that player's belief, other seats play the snapshotted action of their cell. The next statement is `Silence` with probability 1 when nobody speaks, and otherwise uniform over the speakers. Each possible next statement produces a table. Score the table by the section 7 payoff on the hypothesized rows, then average over `k` under the agent's own belief.

The payoff read on roster `k` uses `align_of[k]` filtered by the living set of that hypothesis. It uses the true engine's `alive` mask only when the hypothesis is the true roster. Ballots come from each seat's row after the hypothesized tail update. The demon's murder is read from the demon's row only if that row's demon is still alive, and only among players alive after that hypothesized execution.

The candidate messages are the claim language plus silence, minus banned ids. The power set is legal for the engine and not a search space. On the six-roster URS, `2^6` is small enough to hide an unbounded search. The enumerator will not be.

The driver's stage cap does not bound this lookahead. Inside a hypothetical, a `Silence` updates the table and can change the next action, so the lookahead has to use the same tail check as the true play. Without that, level 1 does not terminate on the policies the plan tells it to score.

Terminal utility revealed at the end of a real play is `S`. The notes point out that two murder targets can produce the same `S`, so the utility does not name the target. There is no written sweep that reweights the table on `S`. Do not add a channel that reveals `murdered`. If terminal beliefs are updated on `S`, use the same 0/1 sweep as execution, and leave every hypothesized target that yields that `S` inside the public cell.

## Acceptance gaps

The three bullets at the end of the plan are real tests. They miss distinctions the same bullets appear to cover.

**Section 2 facts.** "The knowledge facts" should mean all of these, on the original cells, with `M = {2}`:

- Observations and cells at roster 3 match the table in section 2, including P2's predicate bit false.
- At hypothesized roster 2, P2's cell is `{2, 4}` and P3's cell is `{2}`.
- P1's cell meets `M`, so `K_P1 (roster ∈ M)` is false. P2's cell and P3's cell miss `M`, so both know the claim is false.
- `K_P3 (roster ∉ M)` is true and `K_P1 K_P3 (roster ∉ M)` is false.
- P1 does not know that P2 knows the roster. P2, whose cell is `{3}`, does know P1's cell and P3's cell.

The nested pair the plan writes is the important one. The others are the same operator, and they fail if the cell table was built from the wrong `Y` predicate or from 1-based seat ids.

**Score `1` is invisible on the six-roster game.** `D` is the only Evil character. Executing the demon leaves two living Good players, so the proportion is also `1`. A play that scores the proportion will pass the acceptance bullet. The distinct rule needs a living minion: execute `D` in the four-seat slice and the proportion is `2/3` while the score is `1`. `murdered` is none and `alive` has only the demon cleared.

**Score `0` versus a tie.** Both are reachable with three players and one demon. Execute one Good player and murder the other: score `0`. Execute nobody and murder one Good player: living Good equals living Evil, score `1/2`. A comparison written `e' >= g'` fails the second case and passes every test that never hits a tie. "The proportion otherwise" should include this case by value.

**The broadcast-my-cell acceptance does not test the tail likelihood.** For that policy, after each true cell has been published, the only roster consistent with every broadcast in the section 2 URS is roster 3, and the tail likelihood there is 1. An implementation that sets tail likelihood to 1 on every roster that still has positive weight matches the cached table. So does an implementation that forgot the 0 branch.

The transcript half of the test is still doing real work: the stored prefix ends at the last broadcast, and a rebuild from that prefix plus one tail update matches the cache. Add the all-silence script beside it. Its stored prefix is empty, the tail is established at stage 0, and a single stored `Silence` is a failure.

A separate script has to hit the 0 branch. Some live cell must still give positive weight to a roster `k` at which the attributed strategies are silent on the current working transcript and `Say` on some longer silent extension, while the occupied cells stay silent on every extension. Entering execution is still correct. The tail update zeros `k`. One ordinary `Silence` update would leave `k` in place, because the speakers are silent now. The broadcast-my-cell game never builds that situation.

**Four-seat slice.** The plan checks that `A` and `B` are different observations for the minion because the demon pointer differs. The same paragraph also says: if the URS contains the other placements of `E, G, H` with `D` still on P1, the demon's cell in `A` contains every such placement, and the minion's cell is the singleton `{A}`. Both are cell-subset tests. The slice also has to be a legal URS: `E`'s predicate bit is true in `A` and `B`, and `G` and `H` are Good, otherwise those rows violate "exactly one demon" or "Good at least Evil."

**Cross-check the enumerator on the hand-built game.** Three distinct characters, `D` the only demon, full injections, `Y`'s predicate equal to "first seat is `D`", should regenerate the six rows. Row order can differ. Cell ids at roster `(X, Y, D)` cannot.

**Play-record checks the score bullets do not imply.** Undrawn submissions are absent from the transcript and present in `round_log`. Other agents' views do not contain them. Ballots are absent from the public update. A completed demon-execution record has an updated living set and no murder target.

## Smaller notes

- The diagram's return edge is "public statement or execution result." The tail update is a third epistemic event, and utility is how every player learns `S`. The prose is ahead of the diagram.
- `banned` in Representation is a cache of the transcript. Deriving it from the prefix is enough. A second store has to follow the published pairs only.
- Votes start as `None`. The initial living mask is every player. Score starts unset. `Approval | None` is doing that work in the type; the plan's "ballot vector" should too.
- Common knowledge via the connected component stays deferred. One related fact does not need the graph: if two published messages are disjoint, "at least one of those speakers is lying" is the whole URS, so every `K_i` of it holds. "This particular speaker is lying" is the complement of that speaker's message, and it is a `K` test or a `C` test depending on the operator the caller names.
