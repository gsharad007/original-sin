/-
A model of how a shared album is brought up to date with its Drive folder
(`sin_catalog::shares`), and of how two copies of its record are merged
when a sync service kept both. Photos, Drive files and looks are numbers.
-/
namespace OriginalSin.Shares

/-- A copy of one of our photos in the folder: the photo's key in the
library, the copy's Drive id, and how it was made. -/
structure Sent where
  key : Nat
  id : Nat
  look : Nat
  deriving DecidableEq, Repr

/-- What the record says has gone each way. `received` pairs a Drive id
with the key the file was saved under; `stale` holds ids of our copies
that were replaced but not yet put in the bin. -/
structure Share where
  sent : List Sent
  received : List (Nat × Nat)
  stale : List Nat
  deriving DecidableEq, Repr

/-- A photo in the album, and how a copy of it would be made now. -/
structure Member where
  key : Nat
  look : Nat
  deriving DecidableEq, Repr

structure Plan where
  send : List Nat
  remove : List Nat
  fetch : List Nat
  deriving DecidableEq, Repr

/-- The ids of our copies. -/
def Share.ours (s : Share) : List Nat := s.sent.map Sent.id

/-- The keys of photos that came from the folder. -/
def Share.came (s : Share) : List Nat := s.received.map Prod.snd

/-- The ids of files brought in from the folder. -/
def Share.taken (s : Share) : List Nat := s.received.map Prod.fst

/-- The copy sent of a photo, if any. -/
def Share.copyOf (s : Share) (key : Nat) : Option Sent := s.sent.find? (·.key == key)

/-- Whether a photo needs a copy sent: it has none in the folder, or the
one there was made differently. -/
def needsSending (s : Share) (there : List Nat) (m : Member) : Bool :=
  match s.copyOf m.key with
  | some c => !(c.id ∈ there && c.look == m.look)
  | none => true

/-- The copy in the folder that a new one replaces, if any. -/
def replaced (s : Share) (there : List Nat) (m : Member) : Option Nat :=
  match s.copyOf m.key with
  | some c => if c.id ∈ there && c.look != m.look then some c.id else none
  | none => none

/-- `Share::plan`: photos to send, copies to put in the bin, and files
others added to bring in. Photos that came from the folder are never
sent back to it. -/
def plan (s : Share) (members : List Member) (there : List Nat) : Plan :=
  let live := members.filter (fun m => m.key ∉ s.came)
  let gone := s.sent.filter (fun c => c.key ∉ members.map Member.key && c.id ∈ there)
  { send := (live.filter (needsSending s there)).map Member.key
    remove := live.filterMap (replaced s there) ++ gone.map Sent.id ++ s.stale.filter (· ∈ there)
    fetch := there.filter (fun id => id ∉ s.ours && id ∉ s.stale && id ∉ s.taken) }

/-- Copies the other record names of photos this one has sent none of. -/
def fresh (a b : Share) : List Sent := b.sent.filter (fun c => (a.copyOf c.key).isNone)

/-- Copies the other record names of photos this one names another copy
of: two computers each sent one. -/
def lost (a b : Share) : List Sent :=
  b.sent.filter (fun c => match a.copyOf c.key with
    | some x => x.id != c.id
    | none => false)

/-- `Shares::merge`: another copy of the record taken in. Where both name
a copy of the same photo, this one's is kept and the other's becomes
stale; a copy this one still names is never stale. -/
def merge (a b : Share) : Share :=
  let sent := a.sent ++ fresh a b
  { sent
    received := a.received ++ b.received.filter (fun r => r.1 ∉ a.taken)
    stale := ((a.stale ++ b.stale ++ (lost a b).map Sent.id).filter
      (· ∉ sent.map Sent.id)).eraseDups }

end OriginalSin.Shares
