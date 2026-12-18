# Playing a session

This is how a session starts, what each terminal shows, and what you type. The rules of the game are in [GameDef.md](GameDef.md).

A session is one day. Every seat submits at once. One submitted line is drawn and becomes public. A set that seat has already broadcast cannot be said again. When the living seats have finished talking, everyone votes, and the demon may murder. Each seat has its own terminal. The process you start the session from is the driver, not a seat.

## Start

To write a config by answering questions:

```text
cargo run -p play -- wizard
```

That walks through the table size, the characters, the rosters, and who plays each seat. At any question, `?` explains the term. On a numbered menu, `? 2` explains item 2. Enter accepts the default in brackets. `quit` stops without writing a file. Pass a path to choose the file: `cargo run -p play -- wizard my-game.json`.

From the repo root, with a config file:

```text
cargo run -p play -- game.json
```

`--trace` prints every private submission on the driver terminal:

```text
cargo run -p play -- --trace game.json
```

The driver loads the game, opens one socket per watched seat under `session/`, and prints an attach command for each:

```text
seat 0  human           cargo run -p play -- attach session/seat-0.sock
seat 1  Level 1         cargo run -p play -- attach session/seat-1.sock
seat 2  Cover           cargo run -p play -- attach session/seat-2.sock
```

Open a terminal for each of those lines and run it. `attach` only connects that terminal to the socket. Humans and bots use the same command. The driver waits until every required seat has attached, and it names any seat it is still missing.

A human seat always requires a terminal. A bot requires one when the config sets `watch` or `step`. A bot with neither runs in the driver and prints nothing of its own.

The driver terminal then logs attachments, each public line, and the result. It does not take seat commands.

## Names

The game prints a seat as `seat 0 (P1)`. `P1` is seat `0`, `P2` is seat `1`, and so on.

Vote lines, murder lines, and `roster` use the seat or roster number: `0` is P1, and roster `0` is the first roster. Claims may use either form. `demon P1` and `demon 0` are the same claim.

## What a seat terminal shows

At setup, once:

```text
You are seat 0 (P1).
D, Evil, predicate holds, demon is seat 0 (P1).

Characters: D (Evil, demon, predicate: true), X (Good, predicate: true), Y (Good, predicate: demon is P1).
Rosters: 6.
```

Evil seats are told the demon. Good seats are told `demon is none`. The character line is the public list, including each predicate as written in the config.

On later talk turns the terminal adds only the new public line, or that the stage was silence, plus this seat's own submissions that were not drawn. The full transcript stays available with `said`.

A line another seat submitted, and that was not drawn, appears only on that seat's terminal.

## Talk

The prompt is:

```text
[s]ilence, [d]one, say <claim>
```

These three submit an action. The stage does not resolve until every seat has submitted.

| Command | What it does |
| --- | --- |
| `s` | Silence for this stage only. You are prompted again next stage. |
| `d` | Stay silent for the rest of deliberation. You are not prompted again. This is what lets a human seat reach the vote. |
| `say <claim>` | Submit that set. If this seat has already broadcast that set, the line is refused and the prompt repeats. |

`s` from every seat does not end deliberation. The driver asks again. Deliberation ends once every occupied seat will stay silent on every longer stage, or when `stage_cap` is hit. A human who has not typed `d` is treated as willing to speak later, so the driver keeps asking. A bot is not asked; its policy is called, including for that silence check, and the check writes nothing to the bot's terminal. If the cap is hit first, the driver says the play capped and there is no vote.

### Claims

```text
say demon P3
say P2 is D
say P1 is Evil
say Y
say cell
say not demon P1
say demon P1 and P2 is X
say demon P1 or P2 is D
say (demon P1) and not (P2 is D)
say rosters 0,2,4
```

| Claim | What it asserts |
| --- | --- |
| `demon P3` | That seat is the demon. |
| `P2 is D` | That seat holds that character. |
| `P1 is Good` / `P1 is Evil` | That seat has that alignment. |
| `Y` | That character's predicate holds. |
| `cell` | The set of rosters still possible for your own information. |
| `not <claim>` | The complement of that claim. |
| `<claim> and <claim>` | Both. |
| `<claim> or <claim>` | Either. |
| `rosters 0,2,4` | Those roster ids, exactly, when the set is not one of the claims above. |

Parentheses group `and` and `or`. A claim the parser does not recognize is refused, and the prompt repeats, without spending the turn.

The terminal prints a broadcast in those words when the set matches one of them. Otherwise it prints the roster ids and a count, as in `rosters 0,2,5 (3/6)`.

### Looking, without submitting

These work at a talk, vote, or murder prompt. They reprint information and leave the prompt in place.

| Command | What it does |
| --- | --- |
| `look` | Your seat, character, predicate, and demon pointer again, plus the character list. |
| `said` | The public transcript so far, decoded, and your submissions that were not drawn. |
| `roster 3` | Roster 3, one row. The id is 0-based. |
| `help` | The commands. |

## Vote

Everyone is asked, after deliberation. The terminal prints the decoded transcript, then:

```text
Vote seats separated by commas, or empty:
```

`0,2` approves P1 and P3. An empty line approves nobody. Approving yourself or everyone is legal. A number outside the table is refused and the prompt repeats.

## Murder

Only the demon's terminal is asked, and only when the demon was not executed. It prints the execution, the living seats, and the ballot this seat cast, then:

```text
Choose one living seat:
```

Type one living seat number, such as `1`. A dead seat or any other line is refused and the prompt repeats. Every other terminal is told the execution and that the demon is choosing.

## Bot terminals

A watched bot gets the same private view as a human would, then a line naming the action its policy chose:

```text
thinking...
Level 1 chooses: say P2 is X (rosters 0, 1, 3).
```

`thinking...` is printed before the policy runs. On a slow seat that line is the search, not a stuck session.

With `step` set, the terminal then waits:

```text
press enter to submit
```

Enter submits the action the policy chose. It does not change the action. `look`, `said`, `roster`, and `help` work while it waits and do not submit. A bot with `step` left off prints the choice and is already submitted. The human can still be typing. The broadcast is drawn only after every human has submitted and every stepped bot has pressed enter.

A bot terminal never receives `s`, `d`, or `say`. Those are human actions.

## After the game

Each seat is told its own utility. The driver prints the dealt roster, every ballot, the execution, the murder if there was one, the score, and every seat's utility.

`--trace` on the driver also prints every private submission. That includes lines that were not drawn. Leave it off if you are playing a human seat on the side and still want that seat's hidden information to stay hidden.

Closing a seat's terminal ends the session. The driver names the seat and stops. It does not fill in a silence, an empty ballot, or a murder for the dropped seat.

## Config

`game.json` is what `play` loads. One file is one session.

`characters.json`, in the directory you run the wizard from, is not a game. The wizard reads it and adds every character you create, so the next run can pick from that list. A game config still copies in the characters that game uses.

A seat inside a predicate is counted from the character who has the fact. `0` is their own seat, `1` is the next player, and `-1` is the player before them. The table wraps. `{"demon": 1}` means the next player is the demon. `{"demon": "P1"}` is still accepted, and it means the fixed first seat. `{"in_play": "Imp"}` is whether that character was dealt. `{"even": "evil"}` and `{"odd": "demon"}` are the number of Evil players, and the demon's seat number. The first seat is `0`, so that seat is even.

```json
{
  "seed": 1,
  "stage_cap": 32,
  "players": 3,
  "urs": "enumerated",
  "roster": "random",
  "characters": [
    { "name": "D", "alignment": "evil", "demon": true, "predicate": true },
    { "name": "X", "alignment": "good", "demon": false, "predicate": true },
    { "name": "Y", "alignment": "good", "demon": false, "predicate": { "demon": "P1" } }
  ],
  "seats": [
    { "play": "human" },
    { "play": { "level": 1 }, "watch": true, "step": true },
    { "play": "cover", "watch": true }
  ]
}
```

`urs` is `enumerated` or `rows`. `enumerated` builds every legal assignment of the character pool into `players` seats. `rows` uses the roster list you write:

```json
"urs": "rows",
"rows": [
  ["D", "X", "Y"],
  ["D", "Y", "X"]
]
```

Each row is seat `0`, seat `1`, … by character name. A row with two of the same character, no demon, or fewer Good seats than Evil seats is rejected at load.

`roster` is `random` or a roster id. `random` draws uniformly from the rows above. A number deals that roster every time, which is the way to replay a game. The seed also fixes which submitted line is drawn when several seats speak.

`stage_cap` is how many talk stages can be collected before the driver stops without a vote.

`play` is who chooses the real action:

| Value | Who plays |
| --- | --- |
| `"human"` | The attached terminal. |
| `"level0"` | Level 0, broadcasting its cell. `"level0": "silent"` never speaks. |
| `{ "level": 1 }` | Level-k search at that depth. Depth 2 and above is legal and slow. |
| `"focal"` | Focal. |
| `"cover"` | Cover. |
| `"reply"` | Reply. |
| `"demon-support"` | Demon support. |
| `"respond"` | Respond. |
| `"stub"` | Silence, an empty ballot, and a fixed murder. |
| `"mirror"` | Mirror. |
| `"margin"` | Margin. |
| `"diagnose"` | Diagnose. |
| `"bayes"` | Bayes. |

Each seat's belief table is filled by an attributed policy. The default is level-0 broadcast. Set `"attributes": "level0-silent"` to change it. The attributed policy stays level 0. A level-k attributed policy is rejected, because every belief update would run a nested search.

To assign controllers by role after the roster is dealt, replace `seats` with `seats_by_role`:

```json
"seats_by_role": {
  "demon": { "play": "human" },
  "evil": { "play": "cover", "watch": true, "step": true },
  "good": { "play": { "level": 1 }, "watch": true }
}
```

`evil` is the Evil seats other than the demon. `good` is every Good seat. `step` on a bot waits for enter before its action counts. `watch` opens a socket for that bot so you can read the choice. `step` requires a terminal, so it implies `watch`.

## Bot strategies

Each `play` value is one policy. A policy is a pure function of its own information cell, the public transcript, and, for some of them, the belief table. The table is filled by the attributed policy, which defaults to level-0 broadcast. A broadcast that policy would not have said is off that path. If some roster in the cell could still have produced it, the others drop to weight 0. If none could, the old weights stay. Hard knowledge does not move either way: a cell is fixed at setup, and a claim your cell misses is a lie whether or not the table uses it.

Ties on a seat go to the lowest seat number. Level-k talk ties keep the earliest candidate in its search list. There is no private coin.

### Level 0

Two talk rules, one vote, one murder. `"level0"` announces the set of rosters in its own cell, once, then stays silent. `"level0": "silent"` never speaks. The vote is a single seat: the one with the highest credence of being the demon on this row. The murder is the living seat, other than the demon, with the highest credence of being Good.

The talk rule never opens another seat's row. The vote reads this seat's row of the belief table, so it inherits whatever policy filled that table. Under the default, that policy is level-0 broadcast. A room in which every seat really does broadcast its cell then executes the demon on the six-roster game: each true cell is on the transcript, the credence on the true roster is 1, and the demon's own argmax approves itself. That is how Evil loses the room. Announcing the true cell names the demon.

Silence is the other failure. Under the default attribution, a seat that still has a cell to announce and stays quiet is weight 0 in every roster where that announcement was legal. Listeners who trust the table treat the silence as information. The silent seat itself still votes from the prior.

### Level-k

`{ "level": 1 }` and higher. Level \(k\) searches for the action with the best expected score against a room in which every seat, including this one from the next stage on, plays level \(k-1\). Level 1's picture of that room is level-0 broadcast: each seat says its cell once, votes the top demon credence, and the demon kills the living non-demon who looks most Good. The search is not over every subset of the roster table. Talk candidates are silence, the short claim list (a seat's character, alignment, demon-hood, a predicate, one's own cell, and the negations, pairs, and one-step knowledge claims built from those), and nothing else. The vote search is every approval mask. The murder search is every living seat, including the demon.

It is the right action in a room that really is entirely the depth below it, inside that claim list. It is the wrong action in the rooms next to that one.

- The room is shallower. Level 2 is answering level-1 opponents. Against seats that actually announce their cells and vote the top demon, the level-2 line is a reply to a conversation that will not happen. A higher depth is worse against a shallower room.
- The room is the same depth. Each seat is solving the other seats' lower-level problem. Nobody is answering the messages and ballots that will actually be cast.
- The room is mixed. Cover does not announce its cell. Level-k still predicts that every seat will. On the six-roster game, a level-1 Good seated beside a level-0 Good and a Cover demon abstains. The level-0 Good votes the demon, Cover votes its frame, nobody is executed, and the score is 1/2.

An off-script sentence does the same damage as a lie under level 0. One claim that is not the speaker's cell drops the true roster out of the table. The vote and the murder are then optimal in whatever world remains, which can be a single false roster. If the claim was impossible in every roster the listener still holds, the weights snap back and the listener votes as if the sentence had not been said, including when their own cell already proves it is a lie.

The talk and the vote are also two different plans. The value of saying something is the value of saying it and then voting like the depth below. A line whose point is a hedge this seat will only discover at vote time gets no credit. If announcing the cell and then voting the top demon leads to the same execution as silence, level-k stays silent, and at vote time it may cast a mask that silence did not prepare. The murder has the same gap: a failed execution is priced at the kill the lower policy would make, and a level-k demon may kill someone else.

### Cover

Evil seats name one shared frame and vote for it. The frame is the lowest seat other than the demon, and the message is the set of rosters in which that seat is the demon. Both Evil seats can compute it from the demon pointer alone. Good seats play level-0 broadcast, including the level-0 vote. Murder is the level-0 kill.

It assumes the goods might follow that frame. They do not, on the six-roster game, when they are level 0 and the table is attributed to level-0 broadcast. The frame is not a cell, so it is off path, the weights stay where the true cells put them, both goods vote the demon, and Cover is executed. The frame works against a listener who treats "this seat is the demon" as a belief update instead of as an off-path sentence.

### Reply

A Good-shaped policy for every seat. If a broadcast is disjoint from this cell, say the set of rosters at which that is so: this seat knows the claim is false, and the message is that fact. Otherwise announce the cell, as level 0 does. The vote and the murder stay level 0.

The refutation is hard knowledge. It does not depend on a strategy model. It reaches a human who reads the transcript, and a policy that reads the bits. It does not reach a level-0 table. The refutation is not the cell level 0 would have said, so the update either drops the true roster or restores the old weights. Reply then votes the top demon credence anyway, so the extra sentence does not change its own ballot.

### Demon support

Silence, then approve every seat that is still the demon somewhere in the positive support. Murder is the level-0 kill.

It assumes a split is safer than a single name. Approving every live suspect keeps this seat from being the vote that executes a townsfolk. The same spread withholds the vote a bloc needed on the demon. Across both members of a pair, the tallies tie and nobody is executed.

### Respond

Announces its cell, like level 0, and then scores every approval mask. On each roster still in support it fills in the other seats' ballots from a guess, runs the execution, and if the demon lives, the level-0 murder. A Good seat takes the mask with the highest expected score. An Evil seat takes the mask with the lowest. Ties keep the smallest mask, and the empty mask is the smallest, so indifference is abstention.

The guess is the assumption. `Singleton` fills the other ballots with the level-0 vote. The config value `"respond"` is that guess. A second guess, demon support, fills them with the hedge above. Neither guess is the policy that fills the belief table. On the six-roster game against Cover, both guesses see the same restored weights and both abstain. Nobody is executed, and the score is 1/2. When the row really does contain two demon blocs and the other seats really do vote a singleton, the best mask approves both, which is also what level 1 does there.

### Focal

Goods announce their cell, then refute a broadcast the cell misses. Evils announce one of their own cells, chosen so the public name below is the demon as rarely as possible, or stay silent if every such cell names the demon too often. The vote ignores private credence. It keeps announcements that equal some cell of the speaker, and while two of those sets are disjoint it drops the one that conflicts with the most others, breaking ties by dropping the higher seat number. The survivors' intersection names one seat, the demon in the most remaining rosters, and every follower approves that seat and nobody else. Evils dissent only when that name is the demon: they then approve the lowest other seat. Murder reweights the cell by 0.9 when a broadcast matches the speaker's cell in that roster and by 0.1 otherwise, and never drops a roster. It kills the living non-demon with the highest Good weight.

It assumes the other seats are on this plan, or close to it. Goods who follow the public name vote as a bloc, and a strict Good majority clears the threshold. A pair of private top-names, or a hedge, ties that threshold and the demon lives. Soft weights are what keep a surprising sentence from deleting the true roster.

It loses in three rooms. When Good and Evil have the same number of seats, Evil can match the Good tally and nobody dies. A lie that conflicts with only one Good cell survives when the tie-break drops that Good seat: on the six-roster game, rosters 0, 1, and 2 execute the framed seat and the score is 0, and rosters 3, 4, and 5 execute the demon and the score is 1. Against a room you know is Cover, level 0, or Respond, the 0.9 mixture is the wrong model. The right action there is a best response to those policies, scored with the ballot and the murder Focal itself will play afterward.

### Mirror

Goods announce their cell once. Evils announce the cell they would hold in one shared mirror roster: the lowest victim, then the lowest roster, that moves the known demon and leaves every other seat's observation unchanged. The demon and a minion compute the same roster, because the choice uses the demon seat and the roster table, not the speaker's private cell. A roster is coherent when every Good seat's first cell-shaped broadcast is that seat's cell there. Later messages, and claims that are not some cell of the speaker, are ignored. The vote uses the coherent rosters inside the speaker's own cell. If they agree on the demon, Goods approve that seat and Evils approve the lowest seat who is Good throughout, never the demon. If they name two demons, or the transcript is not this pattern, a Good approves a seat only when the raw cell already names a single demon, and otherwise submits an empty ballot. Murder averages the terminal score on that same posterior, after dropping rosters whose Mirror ballots would not have produced the execution you saw.

It assumes the table is on this plan: Goods tell the truth, Evils commit to that one mirror, and a Good votes the demon only when their own cell has already ruled the other worlds out. That is a pure equilibrium, and it is short of the mixed one. A coin between the two surviving demons would score higher, and this crate has no private mix. A public tie-break is worse than abstaining, because the demon can choose the frame so the rule lands on the Good. Abstaining is what the preserved Good does. One vote is short of half, so a framed Good who knows the demon cannot force the execution alone.

On a full Mirror table in the six-roster game, the frame is a function of the demon's seat, not of the true roster. Rosters 2 and 3 are the worlds that frame was not built for. Their coalitions stay unique, the demon is executed, and the score is 1. The other four keep two coherent demons, the preserved Good abstains, nobody is executed, and the score is 1/2. Cover's frame is not a cell, so Mirror ignores it and reads the true cells. A demon who tells the truth or stays silent never builds the second coalition, and the goods execute them.

### Margin

Goods refute a broadcast the cell misses, and otherwise announce the cell once. Evils announce the same shared mirror cell as Mirror. Inside this seat's cell, a player adds one point to a roster when any set they broadcast contains it. A later refutation does not add a second point for a roster the cell already covered. A claim that is not a cell still counts. The band is every roster within \(M\) of the best score, where \(M\) is the number of players who never broadcast. Silence widens the band. It does not name a demon. An all-silent table leaves the band equal to the cell.

A Good approves the demon when every roster in the band names that seat. Otherwise the Good approves the lowest seat who is Evil throughout the band, and otherwise submits an empty ballot. The unique demon comes first, so a known demon is not passed over for a lower minion. An Evil seat never approves the demon. It approves the lowest seat who is Good throughout the band, or nobody. Murder kills the living non-demon who minimizes the average score on the band, and does not drop a roster because of a ballot.

Mirror drops a roster unless every Good announced their cell, and it ignores claims that are not cells. Margin keeps the near-best band and counts those claims. A Good who announces a set that excludes the truth can still move the band. Silence cannot.

It assumes Goods tell the truth or stay quiet, and that one agreeing vote is not yet a bloc. On a full Margin table in the six-roster game, a Good who hears the mirror refutes it, and that refutation contains every roster whose cell misses the lie. The band then keeps two demons for at least one Good. One vote is short of half, nobody is executed, the demon kills a Good, and the score is \(1/2\). Mirror still executes the demon on rosters 2 and 3 of that same game, because it never scores the refutation.

### Diagnosis

Every seat announces its own cell once, then stays silent. The vote does not read the belief table. Each broadcast is an assertion that the roster lies in that set. Silence asserts nothing. Inside this seat's cell, a roster is charged one liar for each speaker who said a set that misses it. The support is the rosters with the fewest liars, when that number is at most the most evils in the roster table. If every roster needs more liars than that, the support is the whole cell.

Goods with one demon in the support approve that seat. Goods with exactly two, on a table whose largest evil team is one seat, approve the lower seat number. That key is public, and there is no private coin. Any other split is an empty ballot. Evils never follow the key. When the support names one demon they approve the lowest seat who is Good in every such roster, and never the demon. Otherwise they approve nobody. Murder kills the living non-demon who minimizes the average score on the support.

It assumes claims are assertions and that the shortest list of liars is the true one. It does not assume the other seats are playing Diagnosis. A sentence the level-0 table would drop still counts here, including a claim that is not a cell.

On a full Diagnosis table in the six-roster game, every true cell contains the dealt roster and each other roster misses someone's cell. The minimum is no liars and one roster. The two goods approve the demon, the demon approves the lowest good, and the score is 1.

The loss is the key. Two rosters that explain the transcript with the same number of liars, and a single evil in the roster table, make every Good approve the lower of the two demon seats. An evil who can choose which of those seats is actually Good can put the key on the Good. The goods then execute that Good.

### Bayes

Infers the roster from what was said, without assuming which policies the other seats run. A speaker's message has a likelihood given the roster, from the speaker's own cell and alignment only. A Good seat says its cell with an unknown probability (summed over a small grid) and otherwise a random claim of the form "my seat holds this Good character with this predicate bit". An Evil seat mostly says such a random claim, and rarely its own cell. Every message keeps a small floor of likelihood, so an off-script sentence reweights the table and never deletes the true roster. The belief table is not read. The posterior is rebuilt from the cell and the transcript.

The vote predicts every other seat with the same model, run from that seat's cell: a Good approves the likeliest demon, an Evil approves the likeliest Good that is neither itself nor the demon. It then takes the mask with the best expected utility against those predictions. The demon's murder is the same expected-utility search. Talk is simple for a Good: announce the cell once. An Evil waits until someone else has spoken, then scores silence and every Good-shaped claim by the expected utility of the transcript it would produce, under the same model of how the other seats vote, and says the best one once.

It assumes talk is independent evidence, and it drops both the draw factor and silence. A lie that is a perfect mimic of a Good cell leaves it with a coin flip. On the six-roster game it executes the demon on every roster against Cover, broadcast, and silent Evil, and it is exploited by Deceive, Mirror, and Margin on some rosters. Bayes Evil against Bayes Goods averages 0.58 over the six rosters.

### Stub

Silence, an empty ballot, and a murder of the lowest living seat other than itself. It does not read the table, the cell, or the transcript. A table of stubs never reaches half the votes on anyone, so the demon murders and the score is the no-execution score. One stub beside a real policy is one missing vote.
