import OriginalSin.Shares

namespace OriginalSin.Shares

variable {s a b : Share} {members : List Member} {there : List Nat} {id key : Nat}

theorem copyOf_mem {c : Sent} (h : s.copyOf key = some c) : c ∈ s.sent ∧ c.key = key := by
  unfold Share.copyOf at h
  exact ⟨List.mem_of_find?_eq_some h, by simpa using List.find?_some h⟩

theorem replaced_mem {m : Member} (h : replaced s there m = some id) :
    ∃ c, s.copyOf m.key = some c ∧ c.id = id ∧ id ∈ there ∧ c.look ≠ m.look := by
  unfold replaced at h
  split at h
  · rename_i c hc
    by_cases hr : c.id ∈ there ∧ c.look ≠ m.look
    · simp [hr] at h
      exact ⟨c, hc, h, h ▸ hr.1, hr.2⟩
    · simp_all
  · simp at h

/-- A photo that came from the folder is never sent back to it. -/
theorem never_sends_back (h : key ∈ (plan s members there).send) : key ∉ s.came := by
  simp only [plan, List.mem_map, List.mem_filter, decide_eq_true_eq] at h
  obtain ⟨m, ⟨⟨_, hm⟩, _⟩, rfl⟩ := h
  exact hm

/-- Only files in the folder are put in the bin. -/
theorem removes_only_what_is_there (h : id ∈ (plan s members there).remove) : id ∈ there := by
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  rcases h with (⟨m, _, hr⟩ | ⟨c, ⟨_, _, hc⟩, rfl⟩) | ⟨_, hthere⟩
  · obtain ⟨_, _, _, hthere, _⟩ := replaced_mem hr
    exact hthere
  · exact hc
  · exact hthere

/-- Only our own copies are put in the bin: ones the record names as sent,
or as replaced. -/
theorem removes_only_ours (h : id ∈ (plan s members there).remove) :
    id ∈ s.ours ∨ id ∈ s.stale := by
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  rcases h with (⟨m, _, hr⟩ | ⟨c, ⟨hc, _⟩, rfl⟩) | ⟨hs, _⟩
  · obtain ⟨c, hc, rfl, _⟩ := replaced_mem hr
    exact Or.inl (List.mem_map.mpr ⟨c, (copyOf_mem hc).1, rfl⟩)
  · exact Or.inl (List.mem_map.mpr ⟨c, hc, rfl⟩)
  · exact Or.inr hs

/-- What is fetched is in the folder and is none of ours, nor a file
already brought in. -/
theorem fetches_only_theirs (h : id ∈ (plan s members there).fetch) :
    id ∈ there ∧ id ∉ s.ours ∧ id ∉ s.stale ∧ id ∉ s.taken := by
  simpa [plan, and_assoc] using h

/-- Nothing is both fetched and put in the bin. -/
theorem fetch_and_remove_apart (hf : id ∈ (plan s members there).fetch)
    (hr : id ∈ (plan s members there).remove) : False := by
  obtain ⟨_, hours, hstale, _⟩ := fetches_only_theirs hf
  rcases removes_only_ours hr with h | h
  · exact hours h
  · exact hstale h

/-- A record whose copies are told apart by photo and by id, none of them
also stale, as `Share::sent_copy` and `Share::removed` keep it. -/
def Share.Sound (s : Share) : Prop :=
  (s.sent.map Sent.key).Nodup ∧ (s.sent.map Sent.id).Nodup ∧ ∀ id ∈ s.stale, id ∉ s.ours

theorem inj_of_nodup_map {α β : Type} {f : α → β} :
    ∀ {l : List α}, (l.map f).Nodup → ∀ {x y : α}, x ∈ l → y ∈ l → f x = f y → x = y
  | [], _, _, _, hx, _, _ => by simp at hx
  | z :: l, h, x, y, hx, hy, he => by
    simp only [List.map_cons, List.nodup_cons, List.mem_map, not_exists, not_and] at h
    rcases List.mem_cons.mp hx with hxz | hxl <;> rcases List.mem_cons.mp hy with hyz | hyl
    · exact hxz.trans hyz.symm
    · exact absurd (hxz ▸ he).symm (h.1 y hyl)
    · exact absurd (hyz ▸ he) (h.1 x hxl)
    · exact inj_of_nodup_map h.2 hxl hyl he

theorem same_copy {c d : Sent} (hn : (s.sent.map Sent.id).Nodup) (hc : c ∈ s.sent)
    (hd : d ∈ s.sent) (h : c.id = d.id) : c = d :=
  inj_of_nodup_map hn hc hd h

theorem same_member {m n : Member} (hn : (members.map Member.key).Nodup) (hm : m ∈ members)
    (hm' : n ∈ members) (h : m.key = n.key) : m = n :=
  inj_of_nodup_map hn hm hm' h

/-- A photo whose copy in the folder is as it would be made now is not sent
again. -/
theorem keeps_what_is_unchanged {m : Member} {c : Sent}
    (hn : (members.map Member.key).Nodup) (hm : m ∈ members) (hc : s.copyOf m.key = some c)
    (ht : c.id ∈ there) (hl : c.look = m.look) : m.key ∉ (plan s members there).send := by
  intro h
  simp only [plan, List.mem_map, List.mem_filter, decide_eq_true_eq] at h
  obtain ⟨n, ⟨⟨hn', _⟩, hneeds⟩, hkey⟩ := h
  have := same_member hn hn' hm hkey
  subst this
  simp [needsSending, hc, ht, hl] at hneeds

/-- In a sound record, a copy in the folder that is as it would be made now
is never put in the bin. -/
theorem never_bins_a_live_copy {m : Member} {c : Sent} (hs : s.Sound)
    (hn : (members.map Member.key).Nodup) (hm : m ∈ members) (hc : s.copyOf m.key = some c)
    (hl : c.look = m.look) : c.id ∉ (plan s members there).remove := by
  obtain ⟨_, hids, hstale⟩ := hs
  obtain ⟨hcs, hck⟩ := copyOf_mem hc
  intro h
  simp only [plan, List.mem_append, List.mem_filterMap, List.mem_map, List.mem_filter,
    Bool.and_eq_true, decide_eq_true_eq] at h
  rcases h with (⟨n, ⟨hn', _⟩, hr⟩ | ⟨d, ⟨hd, hgone, _⟩, hdc⟩) | ⟨hsc, _⟩
  · obtain ⟨d, hd, hdc, _, hlook⟩ := replaced_mem hr
    obtain ⟨hds, hdk⟩ := copyOf_mem hd
    have := same_copy hids hds hcs hdc
    subst this
    have := same_member hn hn' hm (hdk.symm.trans hck)
    subst this
    exact hlook hl
  · have := same_copy hids hd hcs hdc
    subst this
    exact hgone ⟨m, hm, hck.symm⟩
  · exact hstale _ hsc (List.mem_map.mpr ⟨c, hcs, rfl⟩)

theorem merged_ours : (merge a b).ours = (a.sent ++ fresh a b).map Sent.id := rfl

theorem mem_merged_stale : id ∈ (merge a b).stale ↔
    id ∈ a.stale ++ b.stale ++ (lost a b).map Sent.id ∧ id ∉ (merge a b).ours := by
  unfold merge Share.ours
  dsimp only
  rw [List.mem_eraseDups, List.mem_filter, decide_eq_true_eq]

/-- An id either record named as stale, or as a copy the merge dropped, is
still sent or stale after it. -/
theorem merge_keeps_candidate (h : id ∈ a.stale ++ b.stale ++ (lost a b).map Sent.id) :
    id ∈ (merge a b).ours ∨ id ∈ (merge a b).stale := by
  by_cases ho : id ∈ (merge a b).ours
  · exact Or.inl ho
  · exact Or.inr (mem_merged_stale.mpr ⟨h, ho⟩)

/-- Merging two copies of the record forgets none of our copies: each that
either named as sent or stale is still sent or stale, so it is never
fetched as a file someone else added. -/
theorem merge_forgets_no_copy
    (h : id ∈ a.ours ∨ id ∈ a.stale ∨ id ∈ b.ours ∨ id ∈ b.stale) :
    id ∈ (merge a b).ours ∨ id ∈ (merge a b).stale := by
  rcases h with ha | ha | hb | hb
  · obtain ⟨c, hc, rfl⟩ := List.mem_map.mp ha
    exact Or.inl (merged_ours ▸ List.mem_map.mpr ⟨c, List.mem_append_left _ hc, rfl⟩)
  · exact merge_keeps_candidate (List.mem_append_left _ (List.mem_append_left _ ha))
  · obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hb
    cases hx : a.copyOf c.key with
    | none =>
      have hf : c ∈ fresh a b := List.mem_filter.mpr ⟨hc, by simp [hx]⟩
      exact Or.inl (merged_ours ▸ List.mem_map.mpr ⟨c, List.mem_append_right _ hf, rfl⟩)
    | some x =>
      by_cases hid : x.id = c.id
      · have hxs := (copyOf_mem hx).1
        exact Or.inl (merged_ours ▸ List.mem_map.mpr ⟨x, List.mem_append_left _ hxs, hid⟩)
      · have hl : c ∈ lost a b := List.mem_filter.mpr ⟨hc, by simp [hx, hid]⟩
        exact merge_keeps_candidate (List.mem_append_right _ (List.mem_map.mpr ⟨c, hl, rfl⟩))
  · exact merge_keeps_candidate (List.mem_append_left _ (List.mem_append_right _ hb))

/-- After a merge, no copy the record names as sent is also stale. -/
theorem merged_copies_not_stale (h : id ∈ (merge a b).ours) : id ∉ (merge a b).stale := by
  intro hs
  exact (mem_merged_stale.mp hs).2 h

/-- So a file that either computer sent is never fetched after a merge as
one someone else added. -/
theorem merged_never_fetches_ours
    (h : id ∈ a.ours ∨ id ∈ a.stale ∨ id ∈ b.ours ∨ id ∈ b.stale) :
    id ∉ (plan (merge a b) members there).fetch := by
  intro hf
  obtain ⟨_, hours, hstale, _⟩ := fetches_only_theirs hf
  rcases merge_forgets_no_copy h with h | h
  · exact hours h
  · exact hstale h

end OriginalSin.Shares
