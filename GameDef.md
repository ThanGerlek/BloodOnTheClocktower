# Single-Day Blood on the Clocktower: Definitions

Single-day Blood on the Clocktower

- Definitions.
    - A character is a (named) predicate/alignment pair.
        - A predicate is a subset of the URS. A predicate is true if the actual roster is in that set; otherwise it is false.
        - A character’s alignment is either Good or Evil.
        - A Demon is a member of a fixed, public set of Evil characters.
    - A roster is a map from players to character names.
        - No two players can map to the same character.
    - The actual roster is the roster that maps each player to their character.
    - The universal roster set (URS) is a fixed, public set of allowed rosters for the game.
        - In every roster set, there is always exactly one Demon.
        - In every roster set, there are always at least as many Good players as Evil.
    - Public knowledge is common knowledge between all the players. (Private knowledge is not.)
- Setup.
    - The number of players, N, must be at least 3.
    - Every player knows the game. That is, the content of this page is public knowledge.
        - The character set (with predicates, alignments, and Demons) and the URS are also public.
            - The character set is finite (and thus so is the URS).
    - The actual roster is chosen uniformly at random from the URS.
    - Each player privately learns their character according to the actual roster.
    - Each player privately knows whether their character’s predicate is true.
    - Each Evil player privately knows who the Demon is.
    - Players always remember all their own previous actions (even ones that were private, drawn stochastically from a mixed policy, submitted but not broadcast, etc).
- Phase 1: Deliberation.
    - This is an instance of Arbitrary-Length Communication (defined below).
        - A message is a subset of the URS, and the message selection distribution is uniform.
        - The post-communication phase is phase 2+.
- Phase 2: Execution.
    - Every player simultaneously submits a (dis)approval vote for who to execute. They can vote for any set of players (even themselves, or everyone, or no one).
    - If one player gets more votes than anyone else, and at least 50% of the players voted for that player, then that player is executed. Otherwise, no one is executed.
    - If the Demon is executed, then Good wins. The game ends immediately with a Score of 1.
        - This motivates Evil players to sacrifice themselves to protect the Demon.
    - The execution result is common knowledge, but individual ballots are not.
        - This is only relevant for the Demon choosing their target, though.
- Phase 3: Murder.
    - Assuming the Demon has not been executed, the Demon chooses a player to kill (but cannot target a dead player).
        - This allows for the Evil players to mess up, since the Demon doesn't always know every alignment.
    - If there are more Evil players than Good (considering only players still alive after the execution and murder), then Evil wins. The game ends immediately with a Score of 0.
- Scoring the game.
- If neither team has explicitly won, then the game’s Score, S, is the proportion of living players who are Good after the execution and murder. Good players want to maximize it (to 1), and Evil players want to minimize it (to 0).
    - Every Good player receives utility S.
    - Every Evil player receives utility 1-S.

## Arbitrary-Length Communication games

### Definition

- This is a class of games I've defined, intended to represent unrestricted communication.
- Players begin the game with private information. They then communicate over a series of stages.
    - At each stage, every player simultaneously either submits a message (from a finite message set), or
    chooses to remain silent.
    - One of the submitted messages is chosen at random according to distribution F. That message, along with who submitted it, is "broadcasted"
    (becomes common knowledge amongst all the players).
        - If no players submitted a message, that fact is broadcasted.
        - All other information (other messages; who did or didn’t submit; etc) stays private.
            -  Players do remember all of their own previous submissions though, including those not broadcast.
    - Once a message from a player is broadcast, that player cannot submit that message again.
        - Until it gets broadcast, though, they can submit it as many times as they want.
        - Silence is not considered a message, so players can be silent forever.
- "After" the discussion (which is perfectly well defined mathematically, even though the discussion phase is
infinite) comes the "post-discussion game."
    - All players simultaneously take an action.
    - Utilities are awarded purely based on the actions taken post-discussion, not on the message history.

### Implications

It is intentional that there is no termination condition. Because silence is the only allowed repeated action,
all games consist of a "finite game" that ends with a message (unless no one ever sends a message), followed by
complete silence forever. So even though the game tree is infinite, there are only countably many games, and any
single action sequence can be captured with a finite sequence of states.

Analysis of an ALC game cannot use 
