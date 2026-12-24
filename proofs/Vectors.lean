import OriginalSin.Model
import OriginalSin.Gen

open OriginalSin

def genItem (id : Nat) (g : Gen) : Prod Item Gen :=
  let (content, g) := g.below 4
  let (kind, g) := g.below 6
  let (moment, g) := g.below 3
  let (shape, g) := g.below 5
  let (camera, g) := g.below 3
  let (visual, g) := g.below 5
  let (scale, g) := g.below 2
  let (fraction, g) := g.below 4
  let item : Item := {
    id, content, photo := kind != 0,
    moment := if moment == 0 then none else some (moment - 1),
    shape := [1000, 1333, 1343, 1344, 1500].getD shape 1000,
    camera := if camera == 0 then none else some (camera - 1),
    visual := if visual == 0 then none else some ([0, 3, 6, 13].getD (visual - 1) 0),
    scale,
    fraction := if fraction < 2 then none else some (fraction - 2) }
  (item, g)

def genItems : Nat -> Nat -> Gen -> Prod (List Item) Gen
  | 0, _, g => ([], g)
  | n + 1, id, g =>
    let (item, g) := genItem id g
    let (rest, g) := genItems n (id + 1) g
    (item :: rest, g)

def opt : Option Nat -> String
  | some n => toString n
  | none => "-"

def encodeItem (i : Item) : String :=
  s!"{i.id},{i.content},{if i.photo then 1 else 0},{opt i.moment},{i.shape},{opt i.camera},{opt i.visual},{i.scale},{opt i.fraction}"

def ids (xs : List Nat) : String := "+".intercalate (xs.map toString)

def encodeVerdict : Verdict -> String
  | .coveredExact n => s!"x{n}"
  | .coveredMoment n => s!"m{n}"
  | .richer n => s!"h{n}"
  | .redundant n => s!"r{n}"
  | .import_ => "i"
  | .burst cs => s!"b{ids cs}"
  | .lookalike cs => s!"l{ids cs}"

def scenario (g : Gen) : Prod String Gen :=
  let (nl, g) := g.below 4
  let (nt, g) := g.below 5
  let (library, g) := genItems nl 0 g
  let (takeout, g) := genItems nt 0 g
  let line := s!"{";".intercalate (library.map encodeItem)}|{";".intercalate (takeout.map encodeItem)}|{";".intercalate ((judge library takeout).map encodeVerdict)}"
  (line, g)

def scenarios : Nat -> Gen -> List String
  | 0, _ => []
  | n + 1, g =>
    let (line, g) := scenario g
    line :: scenarios n g

def main : IO Unit := do
  IO.println "# original-sin judge vectors: library|takeout|verdicts"
  (scenarios 3000 (Gen.mk 0x9E3779B97F4A7C15)).forM IO.println
