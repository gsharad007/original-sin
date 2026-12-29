import OriginalSin.Model

namespace OriginalSin

variable {library takeout : List Item} {t : Item}

theorem agrees_symm (a b : Option Nat) :
    agrees a b = agrees b a := by
  cases a <;> cases b <;> simp only [agrees] <;>
    first | rfl | (rw [Bool.eq_iff_iff]; simp only [beq_iff_eq]; exact Iff.intro Eq.symm Eq.symm)

theorem shapeCompatible_symm (a b : Nat) : shapeCompatible a b = shapeCompatible b a := by
  simp only [shapeCompatible, Bool.and_comm]

theorem shotAlike_symm {a b : Item} (h : shotAlike a b = true) : shotAlike b a = true := by
  simp only [shotAlike, Bool.and_eq_true, beq_iff_eq] at h |-
  have hsome := h.1.1.1.1
  have hslot := h.1.1.1.2
  have hshape := h.1.1.2
  have hcam := h.1.2
  have hfraction := h.2
  refine And.intro (And.intro (And.intro (And.intro ?_ hslot.symm) ?_) ?_) ?_
  . rw [<- hslot]; exact hsome
  . rw [<- shapeCompatible_symm]; exact hshape
  . rw [<- agrees_symm]; exact hcam
  . rw [<- agrees_symm]; exact hfraction

theorem exact_present_is_skipped (h : (exactOwner library t).isSome = true) :
    (exists i, judgeOne library takeout t = .redundant i) \/
      (exists i, judgeOne library takeout t = .coveredExact i) := by
  cases Option.isSome_iff_exists.mp h with
  | intro l hl =>
    by_cases hr : isRep takeout t = true
    . right; exact Exists.intro l.id (by simp [judgeOne, hr, hl])
    . have hr' : isRep takeout t = false := by simpa using hr
      left; exact Exists.intro (leader takeout t) (by simp [judgeOne, hr'])

theorem has_identical_original_isSome {l : Item} (hl : Membership.mem library l)
    (hc : l.content = t.content) :
    (exactOwner library t).isSome = true := by
  unfold exactOwner
  rw [List.find?_isSome]
  exact Exists.intro l (And.intro hl (by simp [hc]))

theorem originals_win (decision : Nat -> Option Bool) {i : Nat}
    (h : actionOf library takeout decision t = .copy i) :
    forall l, Membership.mem library l -> Ne l.content t.content := by
  intro l hl hc
  rcases exact_present_is_skipped (takeout := takeout) (has_identical_original_isSome hl hc) with
    hj | hj <;> (cases hj with | intro j hj => simp [actionOf, hj] at h)

theorem import_iff :
    judgeOne library takeout t = .import_ <->
      isRep takeout t = true /\ exactOwner library t = none /\
        owners library t = [] /\ twins library t = [] := by
  unfold judgeOne
  by_cases hr : isRep takeout t = true
  . cases hx : exactOwner library t with
    | some l => simp [hr]
    | none =>
      cases ho : owners library t with
      | nil => cases htw : twins library t with
        | nil => simp [hr]
        | cons c cs => simp [hr]
      | cons o ps => cases ps with
        | nil =>
          by_cases hc : (claimants takeout).countP (shotAlike o) == 1 <;>
            by_cases hl : looksLike t o = true <;>
              by_cases hw : richer t o = true <;> simp [hr, hc, hl, hw]
        | cons p ps => simp [hr]
  . have hr' : isRep takeout t = false := by simpa using hr
    simp [hr']

theorem filter_eq_nil_of_append {T : Type} {p : T -> Bool} {a b : List T}
    (h : (a ++ b).filter p = []) : a.filter p = [] := by
  rw [List.filter_eq_nil_iff] at h |-
  intro x hx
  exact h x (List.mem_append_left _ hx)

theorem exactOwner_none_of_append {a b : List Item}
    (h : exactOwner (a ++ b) t = none) : exactOwner a t = none := by
  simp only [exactOwner, List.find?_append] at h
  cases hf : a.find? (fun x => x.content == t.content) with
  | none => exact hf
  | some x => simp [hf] at h

theorem twins_nil_iff (l : List Item) :
    twins l t = [] <-> l.filter (looksLike t) = [] := by
  unfold twins
  constructor <;> intro h
  . have := List.length_mergeSort (l := l.filter (looksLike t))
      (le := fun a b => decide (distance t a < distance t b) ||
        (distance t a == distance t b && decide (a.id <= b.id)))
    rw [h] at this
    exact List.length_eq_zero_iff.mp (by simpa using this.symm)
  . simp [h]

theorem import_monotone {a b : List Item}
    (h : judgeOne (a ++ b) takeout t = .import_) : judgeOne a takeout t = .import_ := by
  rw [import_iff] at h |-
  have hr := h.1
  have hx := h.2.1
  have ho := h.2.2.1
  have htw := h.2.2.2
  refine And.intro hr (And.intro (exactOwner_none_of_append hx) (And.intro ?_ ?_))
  . exact filter_eq_nil_of_append (by simpa [owners] using ho)
  . rw [twins_nil_iff] at htw |-
    exact filter_eq_nil_of_append htw

theorem absolution_idempotent (library takeout : List Item) :
    forall t, Membership.mem takeout t ->
      Ne (judgeOne (library ++ imported library takeout) takeout t) Verdict.import_ := by
  intro t ht hcontra
  have hold := import_monotone hcontra
  have hmem : Membership.mem (imported library takeout) t := by
    simp [imported, List.mem_filter, ht, hold]
  have hsome := has_identical_original_isSome
    (library := library ++ imported library takeout) (t := t) (l := t)
    (List.mem_append_right _ hmem) rfl
  rw [import_iff] at hcontra
  simp [hcontra.2.1] at hsome

theorem same_shape {o : Nat} (h : judgeOne library takeout t = .same o) :
    exists a, Membership.mem library a /\ a.id = o /\ owners library t = [a] /\
      isRep takeout t = true /\ exactOwner library t = none /\
      (claimants takeout).countP (shotAlike a) = 1 /\ richer t a = false /\
      looksLike t a = true := by
  unfold judgeOne at h
  by_cases hr : isRep takeout t = true
  . cases hx : exactOwner library t with
    | some l => simp [hr, hx] at h
    | none =>
      cases ho : owners library t with
      | nil => cases htw : twins library t with
        | nil => simp [hr, hx, ho, htw] at h
        | cons c cs => simp [hr, hx, ho, htw] at h
      | cons a ps => cases ps with
        | nil =>
          by_cases hc : (claimants takeout).countP (shotAlike a) = 1
          . have hmem : Membership.mem (owners library t) a := by simp [ho]
            by_cases hl : looksLike t a = true
            . by_cases hw : richer t a = true
              . simp [hr, hx, ho, hc, hl, hw] at h
              . have hw' : richer t a = false := by simpa using hw
                refine Exists.intro a (And.intro (List.mem_filter.mp hmem).1
                  (And.intro ?_ (And.intro rfl (And.intro hr (And.intro rfl
                    (And.intro hc (And.intro hw' hl)))))))
                simpa [hr, hx, ho, hc, hl, hw'] using h
            . simp [hr, hx, ho, hc, hl] at h
          . simp [hr, hx, ho, hc] at h
        | cons p ps => simp [hr, hx, ho] at h
  . have hr' : isRep takeout t = false := by simpa using hr
    simp [hr'] at h

theorem mem_claimants {r : Item} (hm : Membership.mem takeout r) (hr : isRep takeout r = true) :
    Membership.mem (claimants takeout) r := by
  simp [claimants, List.mem_filter, hm, hr]

theorem same_exclusive
    (hid : forall a, Membership.mem library a -> forall b, Membership.mem library b ->
      a.id = b.id -> a = b)
    {t1 t2 : Item} (m1 : Membership.mem takeout t1) (m2 : Membership.mem takeout t2) {o : Nat}
    (v1 : judgeOne library takeout t1 = .same o)
    (v2 : judgeOne library takeout t2 = .same o) : t1 = t2 := by
  cases same_shape v1 with
  | intro a1 s1 =>
  cases same_shape v2 with
  | intro a2 s2 =>
  have ha1 := s1.1
  have i1 := s1.2.1
  have ow1 := s1.2.2.1
  have r1 := s1.2.2.2.1
  have c1 := s1.2.2.2.2.2.1
  have ha2 := s2.1
  have i2 := s2.2.1
  have ow2 := s2.2.2.1
  have r2 := s2.2.2.2.1
  have same : a1 = a2 := hid a1 ha1 a2 ha2 (i1.trans i2.symm)
  have alike : forall {t : Item}, owners library t = [a1] -> shotAlike a1 t = true := by
    intro t ow
    have hmem : Membership.mem (owners library t) a1 := by simp [ow]
    exact shotAlike_symm (List.mem_filter.mp hmem).2
  have in1 : Membership.mem ((claimants takeout).filter (shotAlike a1)) t1 :=
    List.mem_filter.mpr (And.intro (mem_claimants m1 r1) (alike ow1))
  have in2 : Membership.mem ((claimants takeout).filter (shotAlike a1)) t2 :=
    List.mem_filter.mpr (And.intro (mem_claimants m2 r2) (alike (by rw [same]; exact ow2)))
  rw [List.countP_eq_length_filter] at c1
  cases List.length_eq_one_iff.mp c1 with
  | intro x hx =>
  rw [hx] at in1 in2
  simp at in1 in2
  exact in1.trans in2.symm

theorem same_sole_claimant {o : Nat} (m : Membership.mem takeout t)
    (h : judgeOne library takeout t = .same o) :
    exists a, Membership.mem library a /\ a.id = o /\
      forall r, Membership.mem takeout r -> isRep takeout r = true ->
        shotAlike a r = true -> r = t := by
  cases same_shape h with
  | intro a s =>
  refine Exists.intro a (And.intro s.1 (And.intro s.2.1 ?_))
  intro r hm hr hs
  have ho : Membership.mem (owners library t) a := by simp [s.2.2.1]
  have ht : Membership.mem ((claimants takeout).filter (shotAlike a)) t :=
    List.mem_filter.mpr
      (And.intro (mem_claimants m s.2.2.2.1) (shotAlike_symm (List.mem_filter.mp ho).2))
  have hr' : Membership.mem ((claimants takeout).filter (shotAlike a)) r :=
    List.mem_filter.mpr (And.intro (mem_claimants hm hr) hs)
  have c := s.2.2.2.2.2.1
  rw [List.countP_eq_length_filter] at c
  cases List.length_eq_one_iff.mp c with
  | intro x hx =>
  rw [hx] at ht hr'
  simp at ht hr'
  exact hr'.trans ht.symm

theorem richer_waits_for_a_decision (decision : Nat -> Option Bool) {i : Nat}
    (h : judgeOne library takeout t = .richer i) (hd : decision t.id = none) :
    actionOf library takeout decision t = .decide t.id := by
  simp [actionOf, h, hd]

/-- With no decision made, only a file whose bytes the library or another
file of the Takeout holds is skipped. -/
theorem only_the_same_bytes_are_skipped_unasked
    (h : actionOf library takeout (fun _ => none) t = .skip t.id) :
    (exists i, judgeOne library takeout t = .coveredExact i) \/
      (exists i, judgeOne library takeout t = .redundant i) := by
  unfold actionOf at h
  split at h <;> simp_all

/-- A photo is called the same as one of the library only when its picture
looks like that one. -/
theorem same_looks_alike {o : Nat} (h : judgeOne library takeout t = .same o) :
    exists a, Membership.mem library a /\ a.id = o /\ looksLike t a = true := by
  cases same_shape h with
  | intro a s => exact Exists.intro a (And.intro s.1 (And.intro s.2.1 s.2.2.2.2.2.2.2))

theorem richer_is_strictly_larger {i : Nat} (h : judgeOne library takeout t = .richer i) :
    exists a, Membership.mem library a /\ a.id = i /\ a.scale < t.scale /\
      looksLike t a = true := by
  unfold judgeOne at h
  by_cases hr : isRep takeout t = true
  . cases hx : exactOwner library t with
    | some l => simp [hr, hx] at h
    | none =>
      cases ho : owners library t with
      | nil => cases htw : twins library t with
        | nil => simp [hr, hx, ho, htw] at h
        | cons c cs => simp [hr, hx, ho, htw] at h
      | cons a ps => cases ps with
        | nil =>
          by_cases hc : (claimants takeout).countP (shotAlike a) = 1
          . have hmem : Membership.mem (owners library t) a := by simp [ho]
            by_cases hl : looksLike t a = true
            . by_cases hw : richer t a = true
              . simp [hr, hx, ho, hc, hl, hw] at h
                refine Exists.intro a (And.intro (List.mem_filter.mp hmem).1 (And.intro h ?_))
                exact And.intro (by simpa [richer] using hw) hl
              . simp [hr, hx, ho, hc, hl, hw] at h
            . simp [hr, hx, ho, hc, hl] at h
          . simp [hr, hx, ho, hc] at h
        | cons p ps => simp [hr, hx, ho] at h
  . have hr' : isRep takeout t = false := by simpa using hr
    simp [hr'] at h

end OriginalSin
