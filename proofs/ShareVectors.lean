import OriginalSin.Shares
import OriginalSin.Gen

open OriginalSin OriginalSin.Shares

/-- A decision with one chance in `n` of being yes. -/
def OriginalSin.Gen.chance (g : Gen) (n : Nat) : Prod Bool Gen :=
  let (x, g) := g.below n
  (x == 0, g)

/-- Copies of some of photos 0 to 3, each id ten times its photo and a
little more, so that two records may or may not agree on one. -/
def genSent : List Nat -> Gen -> Prod (List Sent) Gen
  | [], g => ([], g)
  | key :: keys, g =>
    let (skip, g) := g.chance 3
    let (extra, g) := g.below 3
    let (look, g) := g.below 2
    let (rest, g) := genSent keys g
    (if skip then rest else Sent.mk key (10 * key + extra) look :: rest, g)

/-- Files brought in, ids 40 to 42, saved as a photo of the album or as a
photo of their own. -/
def genReceived : List Nat -> Gen -> Prod (List (Prod Nat Nat)) Gen
  | [], g => ([], g)
  | i :: is, g =>
    let (skip, g) := g.chance 2
    let (key, g) := g.below 6
    let (rest, g) := genReceived is g
    (if skip then rest else (40 + i, if key < 4 then key else 10 + i) :: rest, g)

def genIds : Nat -> Gen -> Prod (List Nat) Gen
  | 0, g => ([], g)
  | n + 1, g =>
    let (key, g) := g.below 4
    let (extra, g) := g.below 3
    let (rest, g) := genIds n g
    ((10 * key + extra) :: rest, g)

def genShare (g : Gen) : Prod Share Gen :=
  let (sent, g) := genSent [0, 1, 2, 3] g
  let (received, g) := genReceived [0, 1, 2] g
  let (count, g) := g.below 3
  let (stale, g) := genIds count g
  (Share.mk sent received stale.eraseDups, g)

def genMembers : List Nat -> Gen -> Prod (List Member) Gen
  | [], g => ([], g)
  | key :: keys, g =>
    let (skip, g) := g.chance 2
    let (look, g) := g.below 2
    let (rest, g) := genMembers keys g
    (if skip then rest else Member.mk key look :: rest, g)

def genThere : List Nat -> Gen -> Prod (List Nat) Gen
  | [], g => ([], g)
  | id :: ids, g =>
    let (skip, g) := g.chance 3
    let (rest, g) := genThere ids g
    (if skip || rest.contains id then rest else id :: rest, g)

def sorted (xs : List Nat) : List Nat := xs.mergeSort (fun x y => x <= y)

def dedup : List Nat -> List Nat
  | [] => []
  | x :: xs => if xs.contains x then dedup xs else x :: dedup xs

def nums (xs : List Nat) : String := ",".intercalate ((sorted xs).map toString)

def encodeShare (s : Share) : String :=
  let sent := (s.sent.mergeSort (fun x y => x.key <= y.key)).map fun c => s!"{c.key}:{c.id}:{c.look}"
  let received := (s.received.mergeSort (fun x y => x.1 <= y.1)).map fun r => s!"{r.1}:{r.2}"
  s!"{",".intercalate sent}/{",".intercalate received}/{nums (dedup s.stale)}"

def encodePlan (p : Plan) : String := s!"{nums p.send}|{nums p.remove}|{nums p.fetch}"

def scenario (g : Gen) : Prod String Gen :=
  let (a, g) := genShare g
  let (b, g) := genShare g
  let (members, g) := genMembers [0, 1, 2, 3, 10, 11] g
  let (there, g) := genThere (a.ours ++ a.stale ++ b.ours ++ [40, 41, 42, 50, 51]) g
  let merged := merge a b
  let members' := (members.map fun m => s!"{m.key}:{m.look}")
  let line := s!"{encodeShare a}|{encodeShare b}|{",".intercalate members'}|{nums there}|" ++
    s!"{encodePlan (plan a members there)}|{encodeShare merged}|{encodePlan (plan merged members there)}"
  (line, g)

def scenarios : Nat -> Gen -> List String
  | 0, _ => []
  | n + 1, g =>
    let (line, g) := scenario g
    line :: scenarios n g

def main : IO Unit := do
  IO.println "# shared-album vectors: a|b|members|there|send|remove|fetch|merged|send|remove|fetch"
  (scenarios 2000 (Gen.mk 0x2545F4914F6CDD1D)).forM IO.println
