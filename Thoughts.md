Sd BotC: Development


Sound concrete conclusions:
- If a player makes a claim that’s inconsistent with what I know, then I know that player is lying.
- If two players make contradictory claims, then it’s publicly known that at least one of them is lying.

Bayesian influences:
- If a player makes a claim that is consistent with what I know, then my confidence increases that the claim is true, proportional to the extent that the claim is unlikely to be true given all public information.
    - TODO: what if a player retracts their claim?
- ??? If a player makes a claim, then my confidence that the claim is true and that my beliefs are true both increase, proportional to the claim’s consistency with my beliefs, and proportional to the extent that the claim is unlikely to be true given all public information.


Deciding on an incentive structure.

Should I allow more Evil players than Good?
- Option 1: Disallow Evil majority.
    - Reflects the beginning of the game.
    - Guarantees that every player has an incentive to look Good.
- Option 2: Allow any proportion.
    - Reflects more general game states.
    - No inherent difference between Good and Evil.
- Really, the only way 2 is more general than 1 is that it captures game states where many Good players have been killed. In real games, if Evil ever has the majority, that usually means they immediately win, since they generally know their own (more often than Good does at least).

How should I decide on the voting system?
- I want every player to have an incentive to appear Good. Specifically, if any player(s) are publicly revealed as Evil, then Good should always be able to take advantage. In the real game, that comes from a Good majority, plus repeated rounds: if some number of Evil players are revealed, the Good players can just agree on an order in which to execute them. I can require a Good majority, but split voting becomes an issue if more than one Evil player is revealed.
- Really, what I want is the following:
    - Good players gain utility if the Good players get accurate and precise information about who the Evil players are. More accuracy, for the same precision, is always better. But greater precision is only better if accuracy is high: high precision and low accuracy is worse than anything else.
- I considered approval voting. Here, each player votes for a set of players to execute. The most-voted player is executed, and their team loses. This prevents split votes, but it seems to create additional incentives that aren’t present in the real game.
- So I considered more closely simulating the real game, which uses nomination rounds. Any player can nominate any other player. For every nominee, everyone votes on whether to execute that player. But that’s a whole additional round.
- Except in my simplified model, what if we simulated everyone being nominated? For anyone “not nominated,” all the players could just not vote to execute. So we have an NxN grid of votes… hey wait, it’s approval voting again! Turns out, repeated nominations are just an approximation of sparse approval votes. In the real game, a tie means a draw—no execution. Ideally, I’d like to model that, too.

How should I calculate utilities?
- We define the game’s score (0 <= S <= 1). Then we give every Good player utility S and every Evil player utility 1-S.
- Ideally, S would be the probability of an eventual Good win. But I don’t know that probability.
- Ultimately, voting power is what decides the game. (I’m excluding effects that are (mostly) the same regardless of execution outcome, like information gained overnight.) So I can approximate that probability as the proportion of Good players out of everyone alive.
    - Then if I decide to explicitly model true-win conditions like executing the Demon, I can fix S.


Deciding on a communication structure.

How do I model “unrestricted communication”?
- Enter: axiomatic models!
- Context: Players start with private information. There’s a communication phase, then a “final action” phase.
- Candidate axioms:
    1. Player symmetry: players’ incentives are determined purely by their initial knowledge and their cost function.
    2. Publicity: every sent message and its sender become common knowledge.
    3. Free content: whoever can send can choose any m in M, true or not.
    4. Silence: no one is forced to send a message.
    5. Cheap talk: payoffs depend only on final actions.
    6. Sequentiality: messages are published one at a time.
    7. Anonymity: renaming the players doesn't change the protocol's rules.
    8. Right of reply: after any message, each other player has a later chance to send one before actions.
    9. Bounded length: no conversation exceeds K messages.

Problem: given 1 through 6, Right of Reply and Bounded Length are incompatible.

Options:
- Drop Bounded Length.
    - Infinite games are difficult to analyze—no backwards induction.
    - Might not converge.
    - Probabilistically bounded length?
        - Guarantees convergence, but still difficult to analyze.
- Drop Right of Reply.
    - There is precedent for this, since the real game has a time limit.
    - Set a maximum number of messages?
        - Artifacts are compounded, since there’s an incentive to wait before acting.
        - Global max: Speaking order becomes relevant. Violates Player Symmetry. 
        - Individual max: Players care about their “budget,” which doesn’t exist in the real game. (Forcing other players to waste their budget becomes a valid strategy.)
    - Disallow repeated messages?
        - Drops Free Content.
            - But only weakly, since in the real game, repeated claims are rarely useful.
                - The main issue would be how to represent silence.
            - Reduces to individual budgets (where the limit is the size of the set of claims).
- Drop Cheap Talk.
    - Introduce a cost for later messages?
        - Results might be highly dependent on the precise cost.
- Drop Player Symmetry.
    - Players don’t know each others’ budgets.
        - Results might be highly dependent on the precise distribution.


Final decision: Arbitrary-Length Communication.
- See Definitions.
- Doesn’t guarantee Free Content, Right of Reply, or Bounded Length. But all three are approximated.
    - Not always Free Content, because players can’t endlessly repeat messages.
    - Not always Right of Reply, because if a player is out of messages, they can’t reply.
    - Not always Bounded Length, because games are arbitrarily long.
- Thus, all games consist of a finite game, followed by infinitely many rounds of complete silence.
    - Then we can use backward induction to analyze games whose finite-phase has length less than K.
    - But the length of silence still conveys information, so it’s not true convergence even for large K.
        - But K is still useful. We’re analyzing a subset of accurate games, rather than a full set of less-accurate games.


Another interesting research question:
- What properties do games have, when there exists a state that has infinitely many states *before* it?
    - Or more generally, when states can be ordered using transfinite ordinals?
- When is this well-defined, and when is it not?

What if we remove free will?
- I, the game master, know all the players’ policies. I know that no player will ever send a message again.
- So as soon as that becomes the case, I can tell that to every player, and immediately end the game.
- What can players learn from this?
    - Example 1:
        - WLOG*, my policy from here is: “If the next message `m` satisfies p(m), then I’ll submit s(m). Otherwise, I’ll stay silent.”
        - The game suddenly ends.
        - I now know that no one would have sent an m with p(m).

*Note: I’m pretty sure every policy (from a given state) can be written in the form:
- “If the next message `m` satisfies p(m), then I’ll submit s(m). Otherwise, I’ll stay silent.”
