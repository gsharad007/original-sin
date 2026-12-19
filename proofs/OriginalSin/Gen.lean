/-! A small xorshift generator, the same in every run, for test vectors. -/
namespace OriginalSin

structure Gen where
  state : UInt64

def Gen.next (g : Gen) : Prod UInt64 Gen :=
  let a := g.state ^^^ (g.state <<< 13)
  let b := a ^^^ (a >>> 7)
  let c := b ^^^ (b <<< 17)
  (c, Gen.mk c)

def Gen.below (g : Gen) (n : Nat) : Prod Nat Gen :=
  let (x, g) := g.next
  ((x >>> 11).toNat % n, g)

end OriginalSin
