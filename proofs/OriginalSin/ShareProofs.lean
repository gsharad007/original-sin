import OriginalSin.Shares

namespace OriginalSin.Shares

variable {s a b : Share} {members : List Member} {there : List Nat} {id key : Nat}

theorem copyOf_mem {c : Sent} (h : s.copyOf key = some c) :
    Membership.mem s.sent c /\ c.key = key := by
  unfold Share.copyOf at h
  exact And.intro (List.mem_of_find?_eq_some h) (by simpa using List.find?_some h)

theorem replaced_mem {m : Member} (h : replaced s there m = some id) :
    exists c, s.copyOf m.key = some c /\ c.id = id /\ Membership.mem there id /\
      Ne c.look m.look := by
  unfold replaced at h
  split at h
  . rename_i c hc
    by_cases hr : Membership.mem there c.id /\ Ne c.look m.look
    . simp [hr] at h
      refine Exists.intro c (And.intro hc (And.intro h (And.intro ?_ hr.2)))
      rw [<- h]
      exact hr.1
    . simp_all
  . simp at h

/-- A photo that came from the folder is never sent back to it. -/
theorem never_sends_back (h : Membership.mem (plan s members there).send key) :
    Not (Membership.mem s.came key) := by
  simp only [plan, List.mem_map, List.mem_filter, decide_eq_true_eq] at h
  cases h with
  | intro m hm =>
    rw [<- hm.2]
    exact hm.1.1.2

/-- Only files in the folder are put in the bin. -/
theorem removes_only_what_is_there (h : Membership.mem (plan s members there).remove id) :
    Membership.mem there id := by
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  cases h with
  | inl h =>
    cases h with
    | inl h =>
      cases h with
      | intro _ hm =>
        cases replaced_mem hm.2 with
        | intro _ hc => exact hc.2.2.1
    | inr h =>
      cases h with
      | intro c hc =>
        rw [<- hc.2]
        exact hc.1.2.2
  | inr h => exact h.2

/-- Only our own copies are put in the bin: ones the record names as sent,
or as replaced. -/
theorem removes_only_ours (h : Membership.mem (plan s members there).remove id) :
    Membership.mem s.ours id \/ Membership.mem s.stale id := by
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  cases h with
  | inl h =>
    cases h with
    | inl h =>
      cases h with
      | intro _ hm =>
        cases replaced_mem hm.2 with
        | intro c hc =>
          rw [<- hc.2.1]
          exact Or.inl (List.mem_map.mpr (Exists.intro c (And.intro (copyOf_mem hc.1).1 rfl)))
    | inr h =>
      cases h with
      | intro c hc =>
        rw [<- hc.2]
        exact Or.inl (List.mem_map.mpr (Exists.intro c (And.intro hc.1.1 rfl)))
  | inr h => exact Or.inr h.1

/-- What is fetched is in the folder and is none of ours, nor a file
already brought in. -/
theorem fetches_only_theirs (h : Membership.mem (plan s members there).fetch id) :
    Membership.mem there id /\ Not (Membership.mem s.ours id) /\
      Not (Membership.mem s.stale id) /\ Not (Membership.mem s.taken id) := by
  simpa [plan, and_assoc] using h

/-- Nothing is both fetched and put in the bin. -/
theorem fetch_and_remove_apart (hf : Membership.mem (plan s members there).fetch id)
    (hr : Membership.mem (plan s members there).remove id) : False := by
  have theirs := fetches_only_theirs hf
  cases removes_only_ours hr with
  | inl h => exact theirs.2.1 h
  | inr h => exact theirs.2.2.1 h

/-- A record whose copies are told apart by photo and by id, none of them
also stale, as `Share::sent_copy` and `Share::removed` keep it. -/
def Share.Sound (s : Share) : Prop :=
  (s.sent.map Sent.key).Nodup /\ (s.sent.map Sent.id).Nodup /\
    forall id, Membership.mem s.stale id -> Not (Membership.mem s.ours id)

theorem inj_of_nodup_map {A B : Type} {f : A -> B} :
    forall {l : List A}, (l.map f).Nodup -> forall {x y : A}, Membership.mem l x ->
      Membership.mem l y -> f x = f y -> x = y
  | [], _, _, _, hx, _, _ => by simp at hx
  | z :: l, h, x, y, hx, hy, he => by
    simp only [List.map_cons, List.nodup_cons, List.mem_map, not_exists, not_and] at h
    cases List.mem_cons.mp hx with
    | inl hxz =>
      cases List.mem_cons.mp hy with
      | inl hyz => exact hxz.trans hyz.symm
      | inr hyl =>
        subst hxz
        exact absurd he.symm (h.1 y hyl)
    | inr hxl =>
      cases List.mem_cons.mp hy with
      | inl hyz =>
        subst hyz
        exact absurd he (h.1 x hxl)
      | inr hyl => exact inj_of_nodup_map h.2 hxl hyl he

theorem same_copy {c d : Sent} (hn : (s.sent.map Sent.id).Nodup) (hc : Membership.mem s.sent c)
    (hd : Membership.mem s.sent d) (h : c.id = d.id) : c = d :=
  inj_of_nodup_map hn hc hd h

theorem same_member {m n : Member} (hn : (members.map Member.key).Nodup)
    (hm : Membership.mem members m) (hm' : Membership.mem members n) (h : m.key = n.key) :
    m = n :=
  inj_of_nodup_map hn hm hm' h

/-- A photo whose copy in the folder is as it would be made now is not sent
again. -/
theorem keeps_what_is_unchanged {m : Member} {c : Sent}
    (hn : (members.map Member.key).Nodup) (hm : Membership.mem members m)
    (hc : s.copyOf m.key = some c) (ht : Membership.mem there c.id) (hl : c.look = m.look) :
    Not (Membership.mem (plan s members there).send m.key) := by
  intro h
  simp only [plan, List.mem_map, List.mem_filter, decide_eq_true_eq] at h
  cases h with
  | intro n hn' =>
    have hneeds := hn'.1.2
    have := same_member hn hn'.1.1.1 hm hn'.2
    subst this
    simp [needsSending, hc, ht, hl] at hneeds

/-- In a sound record, a copy in the folder that is as it would be made now
is never put in the bin. -/
theorem never_bins_a_live_copy {m : Member} {c : Sent} (hs : s.Sound)
    (hn : (members.map Member.key).Nodup) (hm : Membership.mem members m)
    (hc : s.copyOf m.key = some c) (hl : c.look = m.look) :
    Not (Membership.mem (plan s members there).remove c.id) := by
  have hids := hs.2.1
  have hstale := hs.2.2
  have hcs := (copyOf_mem hc).1
  have hck := (copyOf_mem hc).2
  intro h
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  cases h with
  | inl h =>
    cases h with
    | inl h =>
      cases h with
      | intro n hn' =>
        cases replaced_mem hn'.2 with
        | intro d hd =>
          have hlook := hd.2.2.2
          have hds := (copyOf_mem hd.1).1
          have hdk := (copyOf_mem hd.1).2
          have := same_copy hids hds hcs hd.2.1
          subst this
          have := same_member hn hn'.1.1 hm (hdk.symm.trans hck)
          subst this
          exact hlook hl
    | inr h =>
      cases h with
      | intro d hd =>
        have hgone := hd.1.2.1
        have := same_copy hids hd.1.1 hcs hd.2
        subst this
        exact hgone (Exists.intro m (And.intro hm hck.symm))
  | inr h => exact hstale _ h.1 (List.mem_map.mpr (Exists.intro c (And.intro hcs rfl)))

theorem merged_ours : (merge a b).ours = (a.sent ++ fresh a b).map Sent.id := rfl

theorem mem_merged_stale : Membership.mem (merge a b).stale id <->
    Membership.mem (a.stale ++ b.stale ++ (lost a b).map Sent.id) id /\
      Not (Membership.mem (merge a b).ours id) := by
  unfold merge Share.ours
  dsimp only
  rw [List.mem_eraseDups, List.mem_filter, decide_eq_true_eq]

/-- An id either record named as stale, or as a copy the merge dropped, is
still sent or stale after it. -/
theorem merge_keeps_candidate
    (h : Membership.mem (a.stale ++ b.stale ++ (lost a b).map Sent.id) id) :
    Membership.mem (merge a b).ours id \/ Membership.mem (merge a b).stale id := by
  by_cases ho : Membership.mem (merge a b).ours id
  . exact Or.inl ho
  . exact Or.inr (mem_merged_stale.mpr (And.intro h ho))

theorem merge_keeps_their_copy {c : Sent} (hc : Membership.mem b.sent c) :
    Membership.mem (merge a b).ours c.id \/ Membership.mem (merge a b).stale c.id := by
  cases hx : a.copyOf c.key with
  | none =>
    have hf : Membership.mem (fresh a b) c := List.mem_filter.mpr (And.intro hc (by simp [hx]))
    rw [merged_ours]
    exact Or.inl (List.mem_map.mpr (Exists.intro c (And.intro (List.mem_append_right _ hf) rfl)))
  | some x =>
    by_cases hid : x.id = c.id
    . have hxs := (copyOf_mem hx).1
      rw [merged_ours]
      exact Or.inl (List.mem_map.mpr (Exists.intro x (And.intro (List.mem_append_left _ hxs) hid)))
    . have hl : Membership.mem (lost a b) c :=
        List.mem_filter.mpr (And.intro hc (by simp [hx, hid]))
      exact merge_keeps_candidate
        (List.mem_append_right _ (List.mem_map.mpr (Exists.intro c (And.intro hl rfl))))

/-- Merging two copies of the record forgets none of our copies: each that
either named as sent or stale is still sent or stale, so it is never
fetched as a file someone else added. -/
theorem merge_forgets_no_copy
    (h : Membership.mem a.ours id \/ Membership.mem a.stale id \/ Membership.mem b.ours id \/
      Membership.mem b.stale id) :
    Membership.mem (merge a b).ours id \/ Membership.mem (merge a b).stale id := by
  cases h with
  | inl ha =>
    cases List.mem_map.mp ha with
    | intro c hc =>
      rw [<- hc.2, merged_ours]
      exact Or.inl (List.mem_map.mpr (Exists.intro c (And.intro (List.mem_append_left _ hc.1) rfl)))
  | inr h =>
    cases h with
    | inl ha => exact merge_keeps_candidate (List.mem_append_left _ (List.mem_append_left _ ha))
    | inr h =>
      cases h with
      | inl hb =>
        cases List.mem_map.mp hb with
        | intro c hc =>
          rw [<- hc.2]
          exact merge_keeps_their_copy hc.1
      | inr hb => exact merge_keeps_candidate (List.mem_append_left _ (List.mem_append_right _ hb))

/-- After a merge, no copy the record names as sent is also stale. -/
theorem merged_copies_not_stale (h : Membership.mem (merge a b).ours id) :
    Not (Membership.mem (merge a b).stale id) := by
  intro hs
  exact (mem_merged_stale.mp hs).2 h

/-- So a file that either computer sent is never fetched after a merge as
one someone else added. -/
theorem merged_never_fetches_ours
    (h : Membership.mem a.ours id \/ Membership.mem a.stale id \/ Membership.mem b.ours id \/
      Membership.mem b.stale id) :
    Not (Membership.mem (plan (merge a b) members there).fetch id) := by
  intro hf
  have theirs := fetches_only_theirs hf
  cases merge_forgets_no_copy h with
  | inl h => exact theirs.2.1 h
  | inr h => exact theirs.2.2.1 h

end OriginalSin.Shares
