# Single-Day Blood on the Clocktower: Process Definition

This is the same game as in `GameDef.md`, stated as a stochastic process. The objects below are the parameters, the world state, the observations available at each decision, the legal choices, the random draws, and the outcome of a finished play.

A play is fully determined by the parameters, the roster draw, a choice at every decision point below, and the deliberation draws. No solution concept is part of this definition.

## Parameters

The following are fixed before play and are common knowledge.

- A finite set of players \(P\), with \(N = |P| \geq 3\).
- A finite set of characters. Each character has a name, an alignment in \(\{\mathrm{Good}, \mathrm{Evil}\}\), and a predicate. Names are unique.
- A demon set: a publicly known set of Evil characters.
- A universal roster set, the URS. A roster is an assignment of characters to players in which no two players share a character. The URS is a publicly known finite set of rosters such that every roster in it has exactly one player whose character is in the demon set, and at least as many Good players as Evil players.
- A predicate on a character is a subset of the URS. The predicate holds when the actual roster lies in that subset.
- A message set \(M\), the set of all subsets of the URS. A message is an element of \(M\). The rules attach no meaning to a message beyond the subset itself and the identity of the player who broadcast it.

The character set, the demon set, the URS, and this definition are common knowledge. \(M\) is finite because the URS is finite.

## World state

The world state has these parts.

- The roster \(r\), an element of the URS. This is the actual assignment of characters to players.
- The living set \(L \subseteq P\). Play begins with \(L = P\).
- The public transcript of deliberation, defined below.
- The execution result: either a player who was executed, or the fact that nobody was executed.
- The murder target, if phase 3 occurs: the player the demon selected.
- The score \(S \in [0, 1]\), defined below, and the utility each player receives from it.

Derived from \(r\), and fixed for the whole play:

- Player \(i\)'s character, alignment, and predicate are the character \(r\) assigns to \(i\), and that character's alignment and predicate.
- The demon player is the unique player whose character lies in the demon set.
- The predicate bit of player \(i\) is the truth value of "\(r\) is in \(i\)'s predicate."

## Initial private views

The roster is drawn uniformly from the URS. After the draw, each player \(i\) learns:

- their own character (and therefore their alignment and the subset that is their predicate, since the character set is public);
- their predicate bit;
- if their alignment is Evil, the identity of the demon player.

A player does not learn the rest of \(r\). An Evil player learns which player is the demon and does not, by this channel, learn any other player's character.

## Decisions and information

There are three kinds of decision. A choice at a decision may depend only on the observation listed for it. Anything not in that observation is hidden at that decision.

The acting player's own earlier actions are part of every observation. The action recorded there is the one actually taken, including an action that stayed private, an action drawn stochastically from a mixed policy, and a message that was submitted but not broadcast. Another player's private action is not part of the observation.

**Deliberation stage \(t = 0, 1, 2, \ldots\).** Every player acts simultaneously.

Observation of player \(i\):

- the parameters;
- \(i\)'s initial private view;
- the public transcript of stages \(0, \ldots, t-1\);
- the action \(i\) took at each earlier stage: silence, or the message \(i\) submitted, whether or not that message was broadcast.

Legal choices: silence, or a message in \(M\) that has not yet been broadcast as \(i\)'s message. Silence may be chosen at every stage, including after every legal message has been used.

Hidden at this decision: the current submissions of the other players; every unbroadcast submission of another player; the roster beyond the initial private view.

**Execution.** Every player acts once, simultaneously, after deliberation has completed.

Observation of player \(i\): the deliberation observation on the completed transcript, including the action \(i\) took at every deliberation stage.

Legal choices: any subset of \(P\), called \(i\)'s ballot. The subset may be empty, \(\{i\}\), or all of \(P\).

Hidden at this decision: the other ballots.

**Murder.** This decision occurs only when the executed player is not the demon player. Only the demon player acts.

Observation of the demon player: the execution observation, the execution result, and the ballot the demon player actually submitted.

Legal choices: any one player in the current living set \(L\).

Hidden at this decision: the other players' ballots.

## Phase 1: Deliberation

Deliberation is an infinite sequence of stages. At stage \(t\), every player submits either silence or one legal message, using only that stage's observation.

The stage is then resolved:

- If every player chose silence, the public event is silence.
- Otherwise one submitting player is drawn uniformly from those who submitted a message at this stage. The public event is that player together with the message they submitted. Each of those players is equally likely, regardless of which message they chose. Submissions that were not drawn are not revealed, and the same player may submit the same message again at a later stage.
- A message that has been broadcast for a player is no longer a legal message for that player. Other players may still broadcast the same subset.

The public transcript is the infinite sequence of these events. Each event is either silence or a pair (player, message). A pair (player, message) occurs at most once in the transcript, because a broadcast message is removed from that player's legal set.

Because each player has finitely many messages and each can be broadcast at most once for them, every transcript contains only finitely many non-silence events. Every completed deliberation therefore consists of a finite transcript prefix followed by an infinite tail of silence. The prefix includes any silence events that occurred before the last non-silence event. Those earlier silence events stay in the transcript; they are public and they are distinct from the infinite tail.

The completed transcript is the transcript available to the execution decision. Two completed transcripts are different when their sequences differ, including when they contain the same broadcasts in the same order but different intervening silence events.

Unbroadcast submissions do not enter the public transcript, the execution rule, the murder rule, or the score. They remain part of the submitting player's later observations.

## Phase 2: Execution

Each player submits a ballot. For each player \(j\), let \(v(j)\) be the number of ballots that contain \(j\).

Player \(j\) is executed when \(v(j)\) is strictly greater than \(v(k)\) for every other player \(k\), and \(v(j) \geq N/2\). Otherwise nobody is executed.

If a player is executed, that player is removed from \(L\). The execution result — the executed player, or the fact that nobody was executed — is common knowledge.

If the executed player is the demon player, the game ends. The score is \(S = 1\). Phase 3 does not occur.

The ballots themselves are not made common knowledge. Each player retains the ballot they actually submitted, including one drawn stochastically from a mixed policy. That ballot is part of the demon player's observation at the murder decision.

## Phase 3: Murder

If the demon player was not executed, the demon player selects one player in \(L\). That player is removed from \(L\).

The rules do not broadcast the murder target. It is known to the demon player, because they chose it, and it is part of the world state used to compute the score.

After this update to \(L\), let \(g'\) be the number of living Good players and \(e'\) the number of living Evil players. If \(e' > g'\), the game ends with score \(S = 0\).

This comparison is applied after the murder, including when the execution alone had already left more living Evil players than living Good players.

## Score and utilities

If the game did not end with \(S = 1\) or \(S = 0\) under the rules above, then

\[
S = \frac{g'}{g' + e'}.
\]

Every Good player receives utility \(S\). Every Evil player receives utility \(1 - S\). Alignment for this payment is the player's character alignment in \(r\), whether or not that player is alive. Receiving a utility reveals \(S\) to that player.

The direct inputs of the score are the roster, the execution result, and, when phase 3 occurs, the murder target. The transcript and the unbroadcast submissions affect the score only by affecting the choices players make from the observations above.

## A play

A play records:

- the parameters;
- the roster \(r\);
- the completed public transcript;
- each player's sequence of deliberation actions, including silence and messages that were not broadcast;
- each player's ballot;
- the execution result;
- the murder target, if phase 3 occurred;
- the final living set, the score \(S\), and the utility of each player.

The random draws inside a play are the uniform draw of \(r\) from the URS and, at each deliberation stage in which at least one player submitted a message, the uniform draw of which submission is broadcast. Every other step is a deterministic function of the world state, the observations, and the choices.

## Properties of every play

These follow from the parameters and the transition rules.

- The roster contains exactly one demon player, and at least as many Good players as Evil players. In particular at least one player is Evil.
- The players who die are the executed player, if any, and the murder target if phase 3 occurs. The target is chosen from \(L\) after the execution, so the two are distinct. Since \(N \geq 3\), the final living set is non-empty, so \(g' + e' \geq 1\) whenever the proportion in the score is used.
- Phase 3 occurs exactly when the demon player is still alive after execution. An executed demon ends the play with \(S = 1\) and with \(L\) updated only by that execution.
- A strict living Evil majority after the murder ends the play with \(S = 0\). An equal number of living Good and Evil players does not; in that case the score is the proportion, which equals \(1 / 2\).
- Non-silence broadcasts are finite in every play. The execution decision is always presented with a completed transcript: a finite prefix and an infinite silent tail.
- The legal message set of each player, at each stage, is a function of the public transcript alone. Which legal message they submit, or whether they stay silent, is not.
- A player's observation grows by public events and by every action that player has already taken, including a private action, an action drawn stochastically from a mixed policy, and a message submitted but not broadcast. It does not grow by another player's unbroadcast submission, by another player's ballot, or by a murder target chosen by someone else, except through the execution result and through the utility that reveals \(S\).
