# Representing Single-Day Blood on the Clocktower

This note describes the data a simulator and its agents need. It sits on top of [GameDef.md](GameDef.md). The process those data interpret is [SimDef.md](SimDef.md). The possible-rosters idea in [Conclusions.md](Conclusions.md) is the hard-knowledge layer below; the confidence update in [Thoughts.md](Thoughts.md) is the weighting inside that layer.

## The representation in one sentence

Index the universal roster set, store an agent’s information as a weight on each index, and treat “what someone else knows” as a function of those weights.

A roster already determines every player’s private signal. The public transcript is common knowledge. When strategies are pure functions of that public transcript and of the agent’s own weights, every player’s belief is determined by which cell of their information partition they occupy. Nested knowledge is then a query over rosters, and the query’s answer is itself a set of rosters, so it is a legal message.

The rest of this note is the types that make that query computable, and the two places where a roster stops being a rich enough world.

## 1. Static game, common knowledge

These objects are fixed before the roster is drawn. Every agent may read them. Nothing here is private.

```text
PlayerId    = 0 .. N-1
CharacterId = 0 .. C-1
RosterId    = 0 .. |URS|-1          # index into the table below

Alignment   = Good | Evil

Character = {
  name:       String
  alignment:  Alignment
  demon:      Bool                    # public subset of the Evil characters
  predicate:  BitSet                  # subset of RosterId, see below
}

Roster      = array of CharacterId, length N
URS         = array of Roster, length R
```

`URS[k]` is the roster with id `k`. In every row, character ids are unique, exactly one seat holds a character with `demon = true`, and the number of Good seats is at least the number of Evil seats.

Derived columns, all length `R`, are worth materializing once:

```text
char_of[k][i]    : CharacterId
align_of[k][i]   : Alignment
demon_of[k]      : PlayerId
good_count[k]    : Int
evil_count[k]    : Int
```

### Sets of rosters are bitsets

Predicates, messages, information cells, and propositions are all subsets of the URS. Store each subset as a bitset of length `R` (or a sorted list of `RosterId`s when a set is very sparse).

```text
BitSet = packed bits, bit k set iff roster k is a member
```

Bitwise AND, OR, and complement are intersection, union, and complement relative to the URS. A proposition `φ` is true in roster `k` exactly when bit `k` of `φ` is set. “Every roster in `A` satisfies `φ`” is `A ⊆ φ`, one bitset test.

Character predicates arrive as whatever the designer wrote (a formula over seats, alignments, demon-hood). Compile them to a `BitSet` at load time and store only the bitset. The simulator evaluates a predicate by testing a bit.

Intern bitsets that will be compared often (predicates, broadcast messages, cells). Give each distinct bitset a `SetId`. Equality, hashing, and the “already broadcast” ban are then integer comparisons. Keep the map `SetId → BitSet` so a message can be expanded back into roster membership.

## 2. Observations and cells

The setup deals each player a signal that is a function of the true roster. That function is the whole private-information model.

```text
Observation = {
  character:      CharacterId
  predicate_holds: Bool
  demon_player:   PlayerId | None
}
```

For roster `k` and player `i`:

- `character` is `char_of[k][i]`.
- `predicate_holds` is bit `k` of that character’s predicate.
- `demon_player` is `demon_of[k]` when `align_of[k][i] = Evil`, and `None` when the seat is Good.

The demon pointer is a separate field because it is extra information. A non-demon Evil character can sit in the same seat, with the same predicate bit, while the demon occupies two different seats. Those two rosters produce different observations, and the pointer is what separates them. A Good seat leaves the field empty even when the rest of the observation happens to imply who the demon is. Inference belongs to the cell, described next. The raw signal stays the triple above.

Two rosters are indistinguishable for player `i` when they produce the same `Observation`. The equivalence class of roster `k` is player `i`’s **cell**:

```text
cell(i, k) = { k' | observation(i, k') = observation(i, k) }
```

Cells are a partition of the URS, one partition per player. The number of distinct observations is at most `C · 2 · (N + 1)`, so there are few cells even when `R` is large. Store the partition, and look cells up by id:

```text
cell_id[i][k]              : Int          # which cell player i occupies in roster k
cell_members[i][c]         : BitSet       # rosters in that cell
cell_obs[i][c]             : Observation  # constant on the cell
```

`cell_id` is `N · R` integers. The member bitsets are one per cell, and together they hold each roster once per player.

This cell is the “possible rosters” set from Conclusions.md at the start of the game, and it stays that set for sound deduction afterward. Setup keeps only the rosters inside the cell. A later message can show that someone is lying, and section 3 puts the resulting probabilities on the rosters that remain. Speakers may say any set, true or false, so the utterance alone leaves the cell’s membership unchanged. Section 4 is where a commonly known pure strategy can assign probability 0 to some of those rosters. The rosters that still have positive weight are a second predicate, defined in section 3. Both predicates are tracked. A call site names which one it is evaluating.

### Reading nested knowledge off the cells

Fix a proposition `φ` as a bitset. Write `K_i φ` for “player `i` knows `φ`”.

Using the Conclusions.md reading (sound deduction from the rules, the private signal, and what the transcript logically forces):

```text
(K_i φ) holds at roster k     iff   cell(i, k) ⊆ φ
```

The set of rosters at which this is true is itself a bitset:

```text
[[K_i φ]]  =  { k | cell(i, k) ⊆ φ }
```

Higher-order knowledge is the same operator, applied again:

```text
(K_i K_j φ) holds at k   iff   cell(i, k) ⊆ [[K_j φ]]
```

No nested data structure is stored. A cell table plus subset tests computes any finite stack `K_{i1} K_{i2} … φ`. Common knowledge is the same idea on the transitive closure: build a graph on rosters with an edge between `k` and `k'` whenever some player’s cell contains both, take the connected component of the true roster, and test whether that component sits inside `φ`. Facts true in every roster in the component are common knowledge. “There is exactly one demon” is common knowledge because it is true throughout the URS. “Player 2 is the demon” is common knowledge only when the true component has collapsed to rosters where that is so. Private signals alone rarely do that, so most character facts stay private even when some player’s cell is a singleton.

`K_i` is sound knowledge from the cell. It does not read weights. Section 3 defines a second operator, `C_i`, for certainty under a strategy model. A sentence names each operator it uses. Nothing rewrites `K_i` into `C_i`, or the reverse.

Any epistemic sentence built from roster-propositions with `K_i`, `C_i`, “and”, “or”, and “not” compiles to a bitset. The message space is already “any set of rosters”, so a sentence like “player 2 knows that player 3 is the demon” is an ordinary message. Agents can say it, and other agents can test it, without extending the message type. Compilation is where a caller turns a chosen operator into a set. Up to that point the operators are different queries.

### Worked cells

Three players, three characters, and the full set of assignments. `D` is the demon and the only Evil character, so Good always outnumbers Evil. The predicate of `D` is the whole URS, and so is the predicate of `X`. The predicate of `Y` is “player 1 is the demon”, the rosters whose first seat is `D`.

| id | seats (P1, P2, P3) | demon |
|----|--------------------|-------|
| 0 | D, X, Y | P1 |
| 1 | D, Y, X | P1 |
| 2 | X, D, Y | P2 |
| 3 | X, Y, D | P3 |
| 4 | Y, D, X | P2 |
| 5 | Y, X, D | P3 |

Cells that matter for the story, true roster `3 = (X, Y, D)`:

| player | observation | cell |
|--------|-------------|------|
| P1 | X, predicate true | {2, 3} |
| P2 | Y, predicate false | {3} |
| P3 | D, predicate true, demon = P3 | {3, 5} |

P1, holding `X`, cannot tell `(X, D, Y)` from `(X, Y, D)`. P2, holding `Y` with a false predicate, has a singleton and knows the roster exactly. P3 knows they are the demon and cannot tell `(X, Y, D)` from `(Y, X, D)`.

From P1’s cell, P2’s situation is different in the two remaining worlds:

| hypothesized roster | P2’s cell | P3’s cell |
|---------------------|-----------|-----------|
| 2 = (X, D, Y) | {2, 4} | {2} |
| 3 = (X, Y, D) | {3} | {3, 5} |

So at the true roster, P1 does not know that P2 knows the roster. In one world P1 still considers, P2 is the demon and still has two rosters open. P2, whose cell is `{3}`, can look up both of those rows and does know the contents of P1’s cell and of P3’s cell.

Now let P2 broadcast the false claim `M = {2}` (“the roster is `(X, D, Y)`”).

- P1’s cell meets `M`, so P1 does not know the claim is false.
- P2’s cell is disjoint from `M`, and so is P3’s. Both know the claim is false. For P2 that is knowledge of their own lie. For P3 it is hard knowledge, obtained with no assumption about honesty: every roster P3 still considers sits outside `M`.

Does P1 know that P3 knows the lie? At roster 2, which P1 still considers, P3’s cell is `{2}`, and the claim is true there. `cell(P1) = {2, 3}` is not a subset of the rosters where P3’s cell misses `M`. So `K_{P1} K_{P3} (roster ∉ M)` is false, while `K_{P3} (roster ∉ M)` is true. The same test, one level up, is the whole nested-knowledge operation.

A minion pointer, as a separate slice. Let the URS contain at least these two rosters, with `E` Evil and not a demon, predicate of `E` true in both:

| id | seats (P1, P2, P3, P4) | demon |
|----|------------------------|-------|
| A | D, E, G, H | P1 |
| B | G, E, D, H | P3 |

Player 2’s character and predicate bit agree in A and B. The demon pointer is P1 in A and P3 in B, so those two observations are different cells. Dropping the pointer from the signal would merge them into `{A, B}`. That split is why `demon_player` is its own field. If the URS also contains the other placements of `E, G, H` with `D` still on P1, the demon’s cell in A contains every such placement, and the demon still has more than one candidate for who holds `E`. The minion’s cell is the singleton `{A}`, so the minion knows who the demon is. Both facts are cell-subset tests.

## 3. Beliefs

Hard knowledge at roster `k` for player `i` is membership in `cell(i, k)`. A belief is a probability distribution on that same index, supported inside the cell.

```text
Belief = array of float, length R    # or sparse RosterId → weight
         # 0 outside the relevant cell
         # sums to 1 over the cell
```

At setup, before any broadcast, the belief in a cell is uniform on its members. That is the prior “uniform on the URS”, conditioned on the observation.

Store a belief for every cell, including cells no current player occupies:

```text
CellTable = belief for every (player, cell) pair
```

Because each player’s cells partition the URS, a full table holds `N · R` weights. That is the same order as the roster table itself.

The table is determined by the URS, the transcript, and the strategies used to interpret the transcript. Under a strategy model that everyone uses, the table is common knowledge. What remains private is which cell a player occupies. Player `i` in cell `c` believes `CellTable[i][c]`. Anyone who wants to know “what would `i` believe if the roster were `k`?” reads `CellTable[i][cell_id[i][k]]`.

That is higher-order belief, the graded form of the same lookup:

```text
credence of j in φ, if the roster is k
    = sum of CellTable[j][cell_id[j][k]] over rosters in φ

i’s expected value of j’s credence in φ
    = sum over k of  (i’s belief at k) · (j’s credence in φ at k)
```

The second quantity is what Thoughts.md gestures at when a claim is consistent with what I know and unlikely on the public information: it is a number read off the table, once the update in the next section has reweighted the cells. Sound knowledge and strategy certainty are different predicates. Both are tracked.

```text
cell_members[i][c]                 # immutable after setup; the set K_i reads
positive_support(CellTable[i][c]) # rosters with weight > 0; the set C_i reads

(K_i φ) holds at roster k   iff   cell(i, k) ⊆ φ
(C_i φ) holds at roster k   iff   positive_support(CellTable[i][cell_id[i][k]]) ⊆ φ
```

`K_i` does not read the weights. `C_i` does not treat a zero-weight roster as still possible. Each extends to a bitset by the subset test in section 2:

```text
[[K_i φ]]  =  { k | cell(i, k) ⊆ φ }
[[C_i φ]]  =  { k | positive_support(CellTable[i][cell_id[i][k]]) ⊆ φ }
```

A stack may mix the operators. `K_i C_j φ` tests the cell against `[[C_j φ]]`. `C_i K_j φ` tests the positive support against `[[K_j φ]]`. `[[C_i φ]]` is recomputed when the table changes. `[[K_i φ]]` changes when `φ` changes. A consumer who wants one word for both substitutes one operator for the other at the call site. The types do not contain that substitution.

Contradictory public claims are sound knowledge, with no weights involved. If the transcript contains sets `M` and `M'` and `M ∩ M' = ∅`, then `K_i` of “at least one of the two speakers is lying” holds for every player, because that proposition is the whole URS, and so it is common knowledge. “This particular speaker is lying” is the complement of their message. `K_i` of that complement holds when the cell misses the message. `C_i` of that complement holds when the positive support misses the message. Those are separate queries.

## 4. How a broadcast updates the table

Deliberation is Arbitrary-Length Communication. One public object records it.

```text
Statement  = Silence | Said(PlayerId, SetId)
Transcript = list of Statement
```

A round’s private submissions are a vector of actions, one per player:

```text
TalkAction = Silence | Say(SetId)
RoundSubs  = array of TalkAction, length N
```

The engine draws a broadcast from a round as follows. If every entry is `Silence`, the statement is `Silence`. Otherwise it chooses uniformly among the players who spoke, and publishes `Said` for the chosen player and the set they submitted. Unpublished submissions stay in the engine log. They are not appended to the transcript.

Once `Said(i, m)` has been published, player `i` may not submit `m` again. The banned set of each player is a function of the transcript, so it is common knowledge. `Silence` is never banned.

### The completed transcript

[SimDef.md](SimDef.md) defines deliberation as an infinite transcript: a finite prefix, including every silence that occurred before the last broadcast, followed by an infinite silent tail. `Transcript` stores that prefix. The tail is the rest of the completed transcript. It is not a list of stored `Silence` values. Strategies read the transcript they have seen, so they may condition on intervening silences and on the length of the current silent run. Two prefixes with the same broadcasts and different intervening silences are different transcripts.

Execution is defined on the completed transcript, tail included. The phase becomes `Execution` on that object. The likelihood of the tail at roster `k` is 1 when the strategies at `k` return silence on every longer silent extension of the prefix, and 0 when some extension would produce a broadcast. That likelihood is part of the update into the execution decision.

A simulator may stop stepping after a fixed number of stages. That bound is an implementation detail. It is not a parameter of the game, and it is not a field of `Engine` or `Agent`.

### Likelihood of one statement

Interpretive strategies are pure: given a cell’s current belief and the transcript so far, the player in that cell has exactly one legal `TalkAction`. (Mixed strategies are section 8.) Then a hypothesized roster `k` names an action for every player, namely the action of that player’s cell at `k`.

Let `S(k)` be the set of players whose action at `k` is `Say`. The likelihood of the observed statement `b` in roster `k` is:

- `1`, if `b` is `Silence` and `S(k)` is empty
- `1 / |S(k)|`, if `b = Said(i, m)` and player `i`’s action at `k` is `Say(m)`
- `0`, otherwise

A player who actually occupies cell `c` uses this likelihood with their own action held fixed at the action cell `c` played. For a pure strategy that action is already the one the roster hypothesis implies, for every roster inside `c`. Conditioning on it changes nothing inside the cell. It matters across cells, which is what other players use when they ask what this player would have done.

### The update

Start each cell uniform on its members, transcript empty.

For each new statement `b`:

1. From the table as it stands, read the unique action of every cell. A cell’s strategy may consult the table, so this snapshot happens before any weight changes.
2. For every player and every cell of that player, let `a` be the snapshotted action. For each roster `k` in the cell, add `log L(b | k)` to that roster’s log-weight. The action profile at `k` is the snapshot of each seat’s cell at `k`, and this cell contributes `a`.
3. Drop rosters whose likelihood is 0. Renormalize the survivors in each cell.

The sweep covers every cell. The probability of `b` under roster `k` depends on what the other seats do in `k`, and those seats act from their own cells’ beliefs. After the sweep, `CellTable` is the epistemic state of the whole table, and the agent’s own belief is the row for their cell.

Log-weights keep a long transcript from underflowing. A cell whose weights all hit 0 is a model failure: the strategy model assigned probability 0 to every roster consistent with the private signal. Keep the unchanged cell around so the failure is visible.

Replay is deterministic given the transcript and the strategy. An agent who missed an intermediate table can rebuild it from the transcript. Caching the table is an optimization.

### What this gives an agent about other agents

After the update, materializing “player `j`’s view if the roster is `k`” is a lookup of `cell_id[j][k]` in the table. Predicting `j`’s next utterance, `j`’s vote, or `j`’s credence that `i` is Evil is running `j`’s strategy, or summing `j`’s weights, on that row.

The same lookup is how an agent chooses a message. Submitting `m` when the others play the actions implied by roster `k` induces a distribution over the next statement (my submission may or may not be the one drawn). Each possible next statement produces a new table. The agent scores those tables by the expected terminal utility in section 7, then averages over `k` in their own belief. That expectation is well-defined because a roster determines the current table-row of every player.

## 5. Messages agents can actually pick

Formally a message is any bitset, and `SetId` is the simulator’s representation. The power set is finite and, for every interesting URS, too large to enumerate. Agents construct bitsets through a claim language. The language is a generator. The object that enters the transcript is still the bitset.

A practical generator, each clause compiling to a bitset by scanning the URS once (or by AND/OR of clauses already compiled):

| claim | bitset |
|-------|--------|
| seat `i` holds character `c` | `{ k \| char_of[k][i] = c }` |
| seat `i` is Good / Evil | filter `align_of` |
| seat `i` is the demon | `{ k \| demon_of[k] = i }` |
| character `c`’s predicate holds | that character’s predicate bitset |
| the roster is exactly my cell | `cell_members` of the speaker’s cell |
| `K_j φ` | `[[K_j φ]]` from section 2 |
| `C_j φ` | `[[C_j φ]]` from section 3 |
| and / or / not of claims | bitwise AND / OR / complement |

“I am the chef” and “this is my entire information cell” are both `SetId`s. Listeners receive the bitset. Two formulas that compile to the same bits are the same message, and a later ban treats them as the same message, including a `K_j φ` and a `C_j φ` whose extensions coincide. The operators remain different queries until a caller compiles one of them. If a future variant wants the wording itself to carry information, add an optional syntax tag beside the `SetId`. The rules as written publish the set.

Strategies should build claims from this language (and from complements and intersections of a handful of clauses), then let the selection rule and the bans operate on `SetId`s. Restricting agents to the language is a restriction of the strategy space. It leaves the simulator able to accept an arbitrary `SetId` if some other strategy submits one.

## 6. Engine state and agent state

Two stores, updated by the same events.

```text
Engine = {
  roster:        RosterId                 # drawn uniformly from the URS
  transcript:    Transcript
  round_log:     list of RoundSubs        # includes submissions that were not broadcast
  banned:        array of set of SetId    # redundant with the transcript; useful as a cache
  votes:         array of Approval | None
  executed:      PlayerId | None
  murdered:      PlayerId | None
  alive:         Bit mask of PlayerId
  phase:         Deliberation | Execution | Murder | Terminal
  score:         Float | None
}

Approval = bit mask of PlayerId          # the set this player votes to execute
```

`round_log` is the only place unpublished submissions exist. Agents do not read it. `votes` is the same kind of record: the ballot vector stays on the engine. Each player remembers the ballot they cast. A pure strategy recovers that ballot from its cell, so `Agent` does not keep a second copy.

```text
Agent = {
  me:         PlayerId
  obs:        Observation                 # the true private signal
  cell:       Int                         # cell_id[me][true roster]
  table:      CellTable                   # beliefs under this agent's strategy model
  transcript: Transcript                  # shared; a pointer into the engine copy is enough
}
```

`obs` is recoverable from any roster that still has positive weight in `table[me][cell]`, since a cell has one observation. Storing it makes the empty-support failure case readable, and it is the input the setup message actually contained.

On setup the engine samples `roster`, computes `observation(i, roster)` for each player, and hands that player their triple. The handoff is that triple alone. The agent finds `cell` by matching it against `cell_obs[me]`, builds the initial uniform table (the table at an empty transcript depends only on public data), and from then on applies section 4 to every broadcast, including `Silence`.

A pure strategy reads `(table, transcript, me, cell)` and returns a `TalkAction`, later an `Approval`, and, for the demon if the game reaches murder, a living `PlayerId`. The murder decision is made after `executed` has been published. The other ballots are not an input. Because the strategy of a cell depends on the table row of that cell, the engine can ask each agent for an action from that agent’s true `Agent` value. The same function, pointed at a counterfactual row, is how agents predict each other. One code path keeps the true row and the attributed row in step.

### Level-k

If a strategy for player `j` itself builds a cell table in order to predict others, it needs a strategy to attribute to them. Attribute level 0. A level-0 policy reads only its own row and the public columns (`demon_of`, `align_of`, the transcript) and does not open other rows. Examples that fit the types: stay silent; broadcast the bitset of one’s own cell; vote for the seat with the highest total weight on “this seat is the demon”.

A level-1 policy builds the table under level-0 attribution, then chooses the action that maximizes expected utility. Level `k` attributes level `k-1`. The stores do not change between levels. The function that fills `CellTable` is parameterized by the strategy it attributes. The engine’s true agents can sit at any levels; an agent’s table matches the true tables of the others exactly when the attributed strategies are the ones they are running.

This also makes the “simulate a character” step in Conclusions.md a concrete call. To imitate the player who holds character `X`, take each roster `k` in your support where someone holds `X`, read that seat’s row `cell_id[seat][k]`, and run the strategy on that row. If those rows agree on the action across your support, imitation is exact in the sense the lemma asks for.

## 7. Execution, murder, score

Votes are simultaneous. Represent each ballot as an `Approval` mask. The tally for seat `p` is the number of ballots whose bit `p` is set.

```text
executed =
    the unique p with tally(p) strictly above every other tally
    and tally(p) * 2 >= N,
    or None if there is no such p
```

`tally * 2 >= N` is “at least half of the players”, with an integer tally: for `N = 5` the threshold is 3, for `N = 4` it is 2.

The execution result is common knowledge. Each ballot stays with the player who cast it and with the engine. That privacy is the demon’s situation at the murder: the demon remembers their own ballot and sees who was executed.

The result reweights the cell table by the same rule as a broadcast. The public signal is `executed`. In roster `k` the likelihood is 1 when the ballots implied by the cells at `k` produce that result, and 0 otherwise. A pure strategy makes the ballot vector a function of `k`, so the likelihood is 0 or 1, and several vectors can share one result. Those vectors stay in the same public cell. Mixed voting, where the likelihood is a sum over ballot profiles, is section 8. The demon’s own ballot is constant on their cell under a pure strategy, so conditioning on it does not split the cell.

If `executed` names a player, clear that player’s bit in `alive`. When that player is the demon, the phase becomes `Terminal` with score `1`. Otherwise the demon, on their own `Agent` row, chooses a player who is still in `alive`. That set still contains the demon. Store the choice in `murdered` and clear that player’s bit. The target stays on the engine and in the demon’s own history. Other players learn the execution result, and at the end they learn the score from their utility. Two living targets can leave the same living-Good proportion, so the score can leave the target unnamed.

If the living Evil count exceeds the living Good count, the score is `0`. Otherwise

```text
score = (living Good) / (living Good + living Evil)
```

At most two players die, and `N ≥ 3`, so at least one player is alive and the denominator is positive. Every Good character receives utility `score`. Every Evil character receives `1 - score`. Dead seats receive utility on the same rule; the payoff is determined by character alignment. The terminal `Engine` record is `(executed, murdered, alive, score)`. Players already know `executed`. The utility tells them `score`.

Agents who plan during deliberation use this same function as the payoff of a hypothesized roster. In roster `k`, after a hypothesized transcript, they read each seat’s ballot off that seat’s table row, compute `executed`, and if the demon is still alive they read the demon’s murder choice off the demon’s row, restricted to the players alive after that execution. The living alignment counts are `align_of[k]` filtered by `alive`. No extra type appears at payoff time. That read is the planner predicting the actions the table implies on each row.

## 8. When a roster is no longer a whole world

The cell table is exact while every strategy is a pure function of `(CellTable, Transcript, PlayerId, cell)`. [SimDef.md](SimDef.md) also puts the player’s own past actions in every observation. In this class those actions are implied by the cell and the transcript: the ban list is public, and the ballot a cell casts is the ballot it did cast. The table does not store them again. Three relaxations add coordinates to a world. Each one has a definite representation.

**Mixed strategies.** A cell no longer names a single action. It names a distribution over `TalkAction` (or over `Approval`). The true likelihood of a broadcast is the sum, over submission profiles, of the probability of the profile times `1/|S|` for the speaker who was drawn (or 1 for total silence). With independent mixing that sum factors by subsets of speakers and costs `2^N` per roster per round, which is the right cost for this `N`.

The deeper change is private randomness. If player `i` mixes and their draw is not the one broadcast, the other players do not learn which action `i` took. Player `i`’s next belief conditions on the draw; everyone else’s attribution has to average over the draws that could have produced the public statement. A roster id no longer determines `i`’s row.

Extend the world:

```text
World = {
  roster:   RosterId
  secrets:  list of RoundSubs      # one vector per completed round
  ballots:  array of Approval      # the ballot each player actually cast
}
```

A player’s information set contains those worlds that match their observation, match the public transcript (each `RoundSubs` must be able to produce the published statement), match their own coordinate of every `RoundSubs`, and match their own entry of `ballots`. Another player’s ballot is a different coordinate. The cell table becomes a table of distributions over `World`. Points are worlds, and player `i`’s accessibility relation is agreement on `i`’s observation, `i`’s own past actions, and the transcript. That is the information set [SimDef.md](SimDef.md) gives each decision.

For simulation, particle weights on `World` are enough. Each particle carries a roster, a fully specified submission history, and a realized ballot vector. Updating on a broadcast multiplies the particle’s weight by the probability of that broadcast given the particle, and the agent’s own particles all share the action the agent actually played. Updating on the execution result multiplies by the probability of the ballot profiles that produce the observed `executed`, with the agent’s own ballot held fixed. Attributing a belief to player `j` under a hypothesized particle means restricting to particles with `j`’s observation, `j`’s secret coordinates, and `j`’s ballot in that particle. Same query shape as section 3, larger points.

**Strategies that read the private log.** Even a pure strategy, if it takes the player’s unpublished attempts as an extra argument, makes those attempts part of the world. They are already the `secrets` field above. A strategy that reads only the cell table does not need them: for a pure strategy the unpublished attempts are implied by the cell and the transcript, and the ban list is already public. Prefer strategies of that form so the simpler table stays exact.

**Private strategy models.** If I attribute level 0 to you and you are in fact level 2, my cell table is the table of my model, and your real `Agent.table` is a different object. Store the model on the agent (`level`, or an explicit strategy identifier) and fill `table` from the strategies that agent attributes. The engine keeps each agent’s true `Agent` for action selection. Queries about “what `j` knows” inside agent `i` read `i`’s table. Queries about what `j` actually believes read `j`’s `Agent`. Reporting both is how a simulation shows misaligned higher-order beliefs.

## 9. Large universal roster sets

Exact cells and an exact table want `R` small enough that an array of `N · R` weights is comfortable. Injections of `N` characters out of a pool of size `C` grow as `C! / (C-N)!` before the demon and majority filters. Past a few million rosters, switch representation and keep the same queries.

**Particles.** A belief is a weighted list of concrete rosters (assignments `PlayerId → CharacterId`), sampled from the URS under the agent’s observation and resampled as broadcasts arrive. The two operators are estimated separately. `K_j φ` is estimated by, for each particle `k`, sampling or enumerating a few rosters with player `j`’s observation at `k`, and averaging the test `φ` on those. The estimate is coarse when cells are large. It stays unbiased if the inner sample is uniform on the cell. `C_j φ` is the separate test that every particle with positive weight lies in `φ`. One estimate is not a stand-in for the other.

**Hard knowledge by constraints.** The observation triple is a complete sufficient statistic for the cell. “Does my cell sit inside `φ`?” can be answered by a constraint check or a count over assignments, with the observation nailed down and `φ` expressed in the claim language. That path answers `K_i` exactly, without building `R`. Particles carry the non-uniform posterior after the first informative broadcast.

**Compile claims once, offline, only for the generators in section 5.** A particle filter never needs a bitset of length `R`. A claim is a predicate on a single assignment, evaluated per particle.

## 10. Cheat sheet

| Object | Represents | Owner |
|--------|------------|-------|
| `URS`, `Character` | the public rules | everyone |
| `BitSet` / `SetId` | a predicate, a message, a proposition, a cell | public once created |
| `Observation` | character, predicate bit, demon pointer | the player who receives it |
| `cell_id`, `cell_members` | the information partition | derived from public data |
| `Transcript` | broadcast statements, in order | common knowledge |
| `CellTable` | every cell’s belief given the transcript and a strategy model | each agent, under their model; common if the model is common |
| `Agent` | own cell plus that table | the agent |
| `Engine.roster`, `round_log` | the true world, including unpublished submissions | the engine |
| `Approval` | the ballot a player cast | engine; that player remembers their own |
| `executed`, `score` | the public execution result, and the payoff the utility reveals | everyone, once each occurs |
| `murdered`, `alive` | the demon's target and the living set | engine; the demon knows the target they chose |
| `World` = roster, secret submissions, and realized ballots | a point once strategies mix or read private logs | particle filter |

The operations agents need. `K` reads the cells. `C` and the credence queries read the table. A caller names the operator.

| Query | Computation |
|-------|-------------|
| Does `K_i φ` hold? | own cell ⊆ `φ` |
| Does `C_i φ` hold? | positive support of own row ⊆ `φ` |
| Does `K_i K_j φ` hold? | every roster in my cell has `cell(j, k) ⊆ φ` |
| Does `K_i C_j φ` hold? | every roster in my cell has `j`’s positive support ⊆ `φ` |
| Does `C_i K_j φ` hold? | every roster in my positive support has `cell(j, k) ⊆ φ` |
| What credence do I give `φ`? | weight of my row on `φ` |
| What credence do I expect `j` to give `φ`? | average, under my row, of `j`’s row-weight on `φ` |
| What state is `j` in if the roster is `k`? | `CellTable[j][cell_id[j][k]]` |
| Which message should I submit? | expected score of the tables each possible broadcast would produce |
