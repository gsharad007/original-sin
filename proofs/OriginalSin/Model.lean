namespace OriginalSin

structure Item where
  id : Nat
  content : Nat
  photo : Bool
  moment : Option Nat
  shape : Nat
  camera : Option Nat
  visual : Option Nat
  scale : Nat
  fraction : Option Nat
  deriving DecidableEq, Repr

inductive Verdict where
  | coveredExact (by_ : Nat)
  | coveredMoment (by_ : Nat)
  | richer (by_ : Nat)
  | redundant (of_ : Nat)
  | import_
  | burst (candidates : List Nat)
  | lookalike (candidates : List Nat)
  deriving DecidableEq, Repr

def Item.slot (i : Item) : Option Nat := if i.photo then i.moment else none

/-- Two values agree unless both are known and they differ. -/
def agrees : Option Nat -> Option Nat -> Bool
  | some a, some b => a == b
  | _, _ => true

def shapeCompatible (a b : Nat) : Bool := a <= b + 10 && b <= a + 10

def shotAlike (a b : Item) : Bool :=
  a.slot.isSome && a.slot == b.slot && shapeCompatible a.shape b.shape &&
    agrees a.camera b.camera && agrees a.fraction b.fraction

def richer (t o : Item) : Bool := o.scale < t.scale

def close (a b : Nat) : Bool := a <= b + 6 && b <= a + 6

def looksLike (a b : Item) : Bool :=
  a.photo && b.photo &&
    match a.visual, b.visual with
    | some x, some y => close x y
    | _, _ => false

def distance (a b : Item) : Nat :=
  let x := a.visual.getD 0
  let y := b.visual.getD 0
  if x <= y then y - x else x - y

def isRep (takeout : List Item) (t : Item) : Bool :=
  takeout.all fun y => !(y.content == t.content && y.id < t.id)

def leader (takeout : List Item) (t : Item) : Nat :=
  ((takeout.filter (fun x => x.content == t.content)).map (fun x => x.id)).foldl min t.id

def exactOwner (library : List Item) (t : Item) : Option Item :=
  library.find? (fun x => x.content == t.content)

def claimants (takeout : List Item) : List Item :=
  takeout.filter (isRep takeout)

def owners (library : List Item) (t : Item) : List Item :=
  library.filter (shotAlike t)

def twins (library : List Item) (t : Item) : List Item :=
  (library.filter (looksLike t)).mergeSort fun a b =>
    distance t a < distance t b || (distance t a == distance t b && a.id <= b.id)

def judgeOne (library takeout : List Item) (t : Item) : Verdict :=
  if !isRep takeout t then .redundant (leader takeout t)
  else match exactOwner library t with
    | some l => .coveredExact l.id
    | none =>
      match owners library t with
      | [] =>
        match twins library t with
        | [] => .import_
        | cs => .lookalike (cs.map (fun x => x.id))
      | [o] =>
        if (claimants takeout).countP (shotAlike o) == 1 && looksLike t o then
          (if richer t o then .richer o.id else .coveredMoment o.id)
        else .burst [o.id]
      | os => .burst (os.map (fun x => x.id))

def judge (library takeout : List Item) : List Verdict :=
  takeout.map (judgeOne library takeout)

inductive Action where
  | copy (id : Nat)
  | skip (id : Nat)
  | decide (id : Nat)
  deriving DecidableEq, Repr

def actionOf (library takeout : List Item) (decision : Nat -> Option Bool) (t : Item) : Action :=
  match judgeOne library takeout t with
  | .import_ => .copy t.id
  | .burst _ | .lookalike _ | .richer _ =>
    match decision t.id with
    | some true => .copy t.id
    | some false => .skip t.id
    | none => .decide t.id
  | .coveredExact _ | .coveredMoment _ | .redundant _ => .skip t.id

def imported (library takeout : List Item) : List Item :=
  takeout.filter fun t => judgeOne library takeout t == .import_

end OriginalSin
