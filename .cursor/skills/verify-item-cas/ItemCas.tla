----------------------------- MODULE ItemCas -----------------------------
\* core.update_item in engram/migrations/011_drop_item_project_text.sql.
\* Lines 56-57 lock the row. Lines 93-101 update only when
\* i.version = p_expected_version, then raise version_conflict otherwise.
\* Both callers already read version 1 and send a non-empty status change.
\* One invocation is one transaction, so the model takes it as one step.
EXTENDS Integers

CONSTANT Broken

VARIABLES version, status, pending, winner

vars == <<version, status, pending, winner>>

Actors == {"mybot", "claude-code"}

Want(a) == IF a = "mybot" THEN "done" ELSE "blocked"

Init ==
  /\ version = 1
  /\ status = "todo"
  /\ pending = Actors
  /\ winner = ""

\* Broken omits the version predicate, so the later call overwrites.
Update(a) ==
  /\ a \in pending
  /\ pending' = pending \ {a}
  /\ IF ~Broken /\ version # 1
     THEN UNCHANGED <<version, status, winner>>
     ELSE /\ version' = version + 1
          /\ status' = Want(a)
          /\ winner' = a

Done ==
  /\ pending = {}
  /\ UNCHANGED vars

Next ==
  \/ \E a \in Actors : Update(a)
  \/ Done

Spec == Init /\ [][Next]_vars

\* Of two writes that both expect version 1, exactly one sticks.
Inv ==
  /\ version \in 1..2
  /\ (winner = "" <=> version = 1 /\ status = "todo" /\ pending = Actors)
  /\ (winner = "mybot" => status = "done" /\ version = 2)
  /\ (winner = "claude-code" => status = "blocked" /\ version = 2)
  /\ (pending = {} => winner # "")

=============================================================================
