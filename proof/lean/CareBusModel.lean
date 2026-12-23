/-!
# CareBusModel — a model of the visitor-facing parts of `compose_reply`

This file is checked by `lean4-prover` (`POST /api/check`). It mirrors three pure
Rust functions in `crates/carebus/src/interaction.rs`:

* `without_citation_markers(answer, bound)` — removes the citation markers the
  answer actually cites (`[1]`, `[1][2]`, `[1, 2]`), keeps a bracket the answer
  does not cite (`[2026]`, or a marker above a finite bound), and drops the space
  that separated the marker from its neighbours. The unnumbered-source branch of
  `sourcesBound` passes `maxMarkerBound`, so no bare numeric marker survives there.
  The Rust loop repeats the scan until it changes nothing, so `strip` below is the
  scan's fixpoint; `strip_idempotent` proves the result is stable for every input,
  including adjacent brackets.
* `unescaped_newlines(answer)` — the `\r\n`, `\n` and `\r` escape sequences in a
  model answer become real newlines, in the same replace order as the Rust chain.
* the `faq` arm of `compose_reply` — an answer is shown only when it cites at
  least one source and has non-blank text; otherwise the fallback is shown.

The model is on `List Char`, not `String`, so the kernel can reduce it with
`decide` and no Mathlib import is needed. It is a MODEL: it does not prove the
Rust implementation. `NegativeControl.lean` is the non-vacuity check.
-/

set_option maxRecDepth 400000

namespace CareBus

/-- The Unicode White_Space set `str::trim` removes (the same set `char::is_whitespace` uses). -/
def isSpace (c : Char) : Bool :=
  let n := c.toNat
  decide (
    (9 ≤ n ∧ n ≤ 13) ∨ n = 32 ∨ n = 133 ∨ n = 160 ∨ n = 5760
      ∨ (8192 ≤ n ∧ n ≤ 8202) ∨ n = 8232 ∨ n = 8233 ∨ n = 8239
      ∨ n = 8287 ∨ n = 12288)

def trimLeft : List Char → List Char
  | [] => []
  | c :: cs => if isSpace c then trimLeft cs else c :: cs

def trimRight (l : List Char) : List Char :=
  (trimLeft l.reverse).reverse

/-- `str::trim`, on the White_Space set above. -/
def trim (l : List Char) : List Char :=
  trimRight (trimLeft l)

/-- One ASCII decimal digit. `Char.toNat` is used because Lean has no `≤` on `Char`. -/
def digitVal (c : Char) : Option Nat :=
  let n := c.toNat
  if decide (48 ≤ n ∧ n ≤ 57) then some (n - 48) else none

/-- `str::parse::<usize>()` for a non-empty all-ASCII-digit list. -/
def parseNat (l : List Char) : Option Nat :=
  if l.isEmpty then none
  else
    l.foldl
      (fun acc c =>
        match acc, digitVal c with
        | some n, some d => some (n * 10 + d)
        | _, _ => none)
      (some 0)

/-- `split(',')`, keeping empty parts (Rust's `str::split` does). -/
def splitComma (l : List Char) : List (List Char) :=
  let rec go (cur : List Char) (acc : List (List Char)) : List Char → List (List Char)
    | [] => acc ++ [cur.reverse]
    | ',' :: rest => go [] (acc ++ [cur.reverse]) rest
    | c :: rest => go (c :: cur) acc rest
  go [] [] l

/-- The Rust closure: every comma-separated, trimmed part parses as a number in
`1..=max`. An empty part does not count, matching `parse::<usize>()` failing. -/
def cited (max : Nat) (inner : List Char) : Bool :=
  let parts := splitComma inner
  !parts.isEmpty
    && parts.all (fun p =>
      match parseNat (trim p) with
      | some n => decide (1 ≤ n ∧ n ≤ max)
      | none => false)

/-- `str::split_once(']')` on the tail: return the text before the first `]` and
the text after it, or `none` when no `]` remains. -/
def takeUntilClose (acc : List Char) : List Char → Option (List Char × List Char)
  | [] => none
  | ']' :: rest => some (acc.reverse, rest)
  | c :: rest => takeUntilClose (c :: acc) rest

/-- The Rust `if out.ends_with(' ') { out.pop() }`: drop ONE trailing space. -/
def dropTrailingSpace (l : List Char) : List Char :=
  match l.reverse with
  | ' ' :: rest => rest.reverse
  | _ => l

/-- The scan, with the caller's fuel standing in for the Rust loop's `while let`.
`out` is the text emitted so far in normal order. One input character (or the
whole `[inner]`) is consumed per step, so `text.length + 1` fuel is always enough. -/
def stripGo (max : Nat) : Nat → List Char → List Char → List Char
  | 0, out, rest => out ++ rest
  | Nat.succ _, out, [] => out
  | Nat.succ n, out, c :: rest =>
      if c = '[' then
        match takeUntilClose [] rest with
        | some (inner, after) =>
            if cited max inner then
              stripGo max n (dropTrailingSpace out) after
            else
              stripGo max n (out ++ ['[']) rest
        | none => out ++ ('[' :: rest)
      else
        stripGo max n (out ++ [c]) rest

/-- One pass of the marker scan, followed by the Rust `trim()`. -/
def stripPass (max : Nat) (text : List Char) : List Char :=
  trim (stripGo max (text.length + 1) [] text)

/-- The pass repeated until it changes nothing. Each changing pass strictly shortens the text
(below), so `text.length + 1` passes are always enough. -/
def stripFix (max : Nat) : Nat → List Char → List Char
  | 0, text => text
  | Nat.succ fuel, text =>
      if stripPass max text = text then text else stripFix max fuel (stripPass max text)

/-- `without_citation_markers`: the scan's fixpoint. -/
def strip (max : Nat) (text : List Char) : List Char :=
  stripFix max (text.length + 1) text

/-- `pat` is a prefix of `text`. -/
def startsWith : List Char → List Char → Bool
  | [], _ => true
  | _ :: _, [] => false
  | p :: ps, c :: cs => p = c && startsWith ps cs

/-- `str::replace` for a non-empty pattern: one non-overlapping occurrence at a time, left to
right, never re-scanning a replacement. `fuel` covers the input length. -/
def replaceAll (pat rep : List Char) : Nat → List Char → List Char
  | 0, _ => []
  | Nat.succ _, [] => []
  | Nat.succ n, c :: cs =>
      if startsWith pat (c :: cs) then
        rep ++ replaceAll pat rep n ((c :: cs).drop pat.length)
      else c :: replaceAll pat rep n cs

/-- `unescaped_newlines`: the model answer's escape sequences as real newlines, in the Rust
chain's order (`\r\n`, then `\n`, then `\r`). -/
def unescape (text : List Char) : List Char :=
  let s1 := replaceAll ['\\', 'r', '\\', 'n'] ['\n'] (text.length + 1) text
  let s2 := replaceAll ['\\', 'n'] ['\n'] (s1.length + 1) s1
  replaceAll ['\\', 'r'] ['\n'] (s2.length + 1) s2

/-- Any marker number `str::parse::<usize>()` can produce on the 64-bit targets. -/
def maxMarkerBound : Nat := 2 ^ 64 - 1

/-- The maximum of a non-empty list of numbers, or `none` for an empty list. -/
def maxOpt : List Nat → Option Nat
  | [] => none
  | n :: ns => some (ns.foldl max n)

/-- The Rust `bound`: the highest positive per-document `number` when every source carries one;
else an unbounded marker bound when the list is non-empty and ANY source lacks a positive
numeric `number` (a filtered `sources[]` is not numbered 1..n by position and a positional map
would name the wrong article); else the deduped cited count for an empty list. -/
def sourcesBound (numbers : List (Option Nat)) (citedCount : Nat) : Nat :=
  let present := (numbers.filterMap id).filter (fun n => decide (n > 0))
  if present.length = numbers.length then
    match maxOpt present with
    | some n => n
    | none => citedCount
  else
    maxMarkerBound

/-- The reply a visitor reads: the fallback, or the model answer with its markers
removed. The exact fallback text is not part of the proof; the branch is. -/
inductive Reply where
  | fallback
  | answer (text : List Char)
  deriving DecidableEq, Repr

/-- The `faq` arm of `compose_reply`: trim, the escape conversion, the marker fixpoint. -/
def composeFaq
    (numbers : List (Option Nat))
    (citations : List Nat)
    (answer : Option (List Char)) : Reply :=
  let bound := sourcesBound numbers citations.length
  match answer with
  | none => Reply.fallback
  | some a =>
      if citations.isEmpty then Reply.fallback
      else if (trim a).isEmpty then Reply.fallback
      else Reply.answer (strip bound (unescape (trim a)))

/-! ## Length: the stripper never grows the text -/

theorem trimLeft_length_le (l : List Char) : (trimLeft l).length ≤ l.length := by
  induction l with
  | nil => simp [trimLeft]
  | cons c cs ih =>
      unfold trimLeft
      split
      · simp only [List.length_cons]
        omega
      · simp

theorem trimRight_length_le (l : List Char) : (trimRight l).length ≤ l.length := by
  unfold trimRight
  have h := trimLeft_length_le l.reverse
  rw [List.length_reverse] at h
  rw [List.length_reverse]
  exact h

theorem trim_length_le (l : List Char) : (trim l).length ≤ l.length := by
  unfold trim
  exact Nat.le_trans (trimRight_length_le _) (trimLeft_length_le _)

theorem dropTrailingSpace_length_le (l : List Char) :
    (dropTrailingSpace l).length ≤ l.length := by
  unfold dropTrailingSpace
  split
  · rename_i rest heq
    have hlen : l.length = rest.length + 1 := by
      rw [← List.length_reverse, heq]
      simp
    rw [List.length_reverse]
    omega
  · exact Nat.le_refl _

theorem takeUntilClose_snd_length_le (acc : List Char) (l : List Char)
    (inner after : List Char) (h : takeUntilClose acc l = some (inner, after)) :
    after.length ≤ l.length := by
  induction l generalizing acc with
  | nil => simp [takeUntilClose] at h
  | cons c cs ih =>
      by_cases hc : c = ']'
      · subst hc
        simp [takeUntilClose] at h
        obtain ⟨rfl, rfl⟩ := h
        simp
      · have h' : takeUntilClose (c :: acc) cs = some (inner, after) := by
          simpa [takeUntilClose, hc] using h
        have ih' := ih (c :: acc) h'
        simp only [List.length_cons]
        omega

theorem stripGo_length_le (max fuel : Nat) (out rest : List Char)
    (h : rest.length ≤ fuel) :
    (stripGo max fuel out rest).length ≤ out.length + rest.length := by
  induction fuel generalizing out rest with
  | zero =>
      have hnil : rest = [] := List.eq_nil_of_length_eq_zero (by omega)
      subst hnil
      simp [stripGo]
  | succ n ih =>
      cases rest with
      | nil => simp [stripGo]
      | cons c cs =>
          simp only [stripGo]
          by_cases hc : c = '['
          · simp only [hc, if_true]
            cases htc : takeUntilClose [] cs with
            | none =>
                simp only [List.length_append, List.length_cons] at h ⊢
                omega
            | some p =>
                obtain ⟨inner, after⟩ := p
                by_cases hcited : cited max inner = true
                · simp [hcited]
                  have hcs : cs.length ≤ n := by
                    simp only [List.length_cons] at h
                    omega
                  have hafter_cs := takeUntilClose_snd_length_le [] cs inner after htc
                  have hafter : after.length ≤ n := by omega
                  have hout := dropTrailingSpace_length_le out
                  have hrec := ih (dropTrailingSpace out) after hafter
                  omega
                · simp [hcited]
                  have hcs : cs.length ≤ n := by
                    simp only [List.length_cons] at h
                    omega
                  have hrec := ih (out ++ ['[']) cs hcs
                  simp only [List.length_append, List.length_cons, List.length_nil] at hrec ⊢
                  omega
          · simp only [hc, if_false]
            have hcs : cs.length ≤ n := by
              simp only [List.length_cons] at h
              omega
            have hrec := ih (out ++ [c]) cs hcs
            simp only [List.length_append, List.length_cons, List.length_nil] at hrec ⊢
            omega

theorem stripPass_length_le (max : Nat) (text : List Char) :
    (stripPass max text).length ≤ text.length := by
  unfold stripPass
  have hscan : (stripGo max (text.length + 1) [] text).length ≤ text.length := by
    have h := stripGo_length_le max (text.length + 1) [] text (by omega)
    simp only [List.length_nil] at h
    omega
  exact Nat.le_trans (trim_length_le _) hscan

/-! ## Strictness: any changing pass strictly shortens the text -/

theorem trimLeft_eq_or_shorter (l : List Char) :
    trimLeft l = l ∨ (trimLeft l).length < l.length := by
  induction l with
  | nil => simp [trimLeft]
  | cons c cs ih =>
      unfold trimLeft
      split
      · right
        rcases ih with h | h
        · rw [h]
          simp only [List.length_cons]
          omega
        · simp only [List.length_cons]
          omega
      · left
        rfl

theorem trimRight_eq_or_shorter (l : List Char) :
    trimRight l = l ∨ (trimRight l).length < l.length := by
  unfold trimRight
  rcases trimLeft_eq_or_shorter l.reverse with h | h
  · left
    simp [h]
  · right
    rw [List.length_reverse]
    rw [List.length_reverse] at h
    exact h

theorem trim_eq_or_shorter (l : List Char) :
    trim l = l ∨ (trim l).length < l.length := by
  unfold trim
  rcases trimLeft_eq_or_shorter l with h | h
  · rw [h]
    exact trimRight_eq_or_shorter l
  · right
    have hle := trimRight_length_le (trimLeft l)
    omega

theorem stripGo_eq_or_shorter (max fuel : Nat) (out rest : List Char)
    (h : rest.length ≤ fuel) :
    stripGo max fuel out rest = out ++ rest ∨
      (stripGo max fuel out rest).length < (out ++ rest).length := by
  induction fuel generalizing out rest with
  | zero =>
      have hnil : rest = [] := List.eq_nil_of_length_eq_zero (by omega)
      subst hnil
      simp [stripGo]
  | succ n ih =>
      cases rest with
      | nil => simp [stripGo]
      | cons c cs =>
          simp only [stripGo]
          by_cases hc : c = '['
          · simp only [hc, if_true]
            cases htc : takeUntilClose [] cs with
            | none =>
                left
                simp
            | some p =>
                obtain ⟨inner, after⟩ := p
                by_cases hcited : cited max inner = true
                · simp only [hcited, if_true]
                  right
                  have hcs : cs.length ≤ n := by
                    simp only [List.length_cons] at h
                    omega
                  have hafter := takeUntilClose_snd_length_le [] cs inner after htc
                  have hout := dropTrailingSpace_length_le out
                  have hle := stripGo_length_le max n (dropTrailingSpace out) after (by omega)
                  simp only [List.length_append, List.length_cons]
                  omega
                · simp [hcited]
                  have hcs : cs.length ≤ n := by
                    simp only [List.length_cons] at h
                    omega
                  rcases ih (out ++ ['[']) cs hcs with heq | hlt
                  · left
                    rw [heq]
                    simp
                  · right
                    simp only [List.length_append, List.length_cons, List.length_nil] at hlt ⊢
                    omega
          · simp only [hc, if_false]
            have hcs : cs.length ≤ n := by
              simp only [List.length_cons] at h
              omega
            rcases ih (out ++ [c]) cs hcs with heq | hlt
            · left
              rw [heq]
              simp
            · right
              simp only [List.length_append, List.length_cons, List.length_nil] at hlt ⊢
              omega

theorem stripPass_eq_or_shorter (max : Nat) (text : List Char) :
    stripPass max text = text ∨ (stripPass max text).length < text.length := by
  unfold stripPass
  rcases stripGo_eq_or_shorter max (text.length + 1) [] text (by omega) with h | h
  · rw [h]
    simp only [List.nil_append]
    exact trim_eq_or_shorter text
  · right
    simp only [List.nil_append] at h
    have hle := trim_length_le (stripGo max (text.length + 1) [] text)
    omega

/-! ## Idempotence: the fixpoint is stable for every input -/

theorem stripFix_stable (max fuel : Nat) (text : List Char)
    (h : text.length ≤ fuel) :
    stripPass max (stripFix max fuel text) = stripFix max fuel text := by
  induction fuel generalizing text with
  | zero =>
      have hnil : text = [] := List.eq_nil_of_length_eq_zero (by omega)
      subst hnil
      simp [stripFix, stripPass, stripGo, trim, trimLeft, trimRight]
  | succ n ih =>
      by_cases hstep : stripPass max text = text
      · simp [stripFix, hstep]
      · simp only [stripFix, hstep, if_false]
        apply ih
        rcases stripPass_eq_or_shorter max text with heq | hlt
        · exact absurd heq hstep
        · omega

theorem stripFix_of_stable (max fuel : Nat) (text : List Char)
    (h : stripPass max text = text) :
    stripFix max (fuel + 1) text = text := by
  simp [stripFix, h]

theorem strip_idempotent (max : Nat) (text : List Char) :
    strip max (strip max text) = strip max text := by
  unfold strip
  let y := stripFix max (text.length + 1) text
  have hy : stripPass max y = y := by
    show stripPass max (stripFix max (text.length + 1) text) =
      stripFix max (text.length + 1) text
    exact stripFix_stable max (text.length + 1) text (by omega)
  show stripFix max (y.length + 1) y = y
  exact stripFix_of_stable max y.length y hy

/-! ## The escape conversion -/

theorem startsWith_length_le : ∀ (pat text : List Char),
    startsWith pat text = true → pat.length ≤ text.length
  | [], _, _ => by simp
  | _ :: _, [], h => by simp [startsWith] at h
  | _ :: ps, _ :: cs, h => by
      simp only [startsWith, Bool.and_eq_true] at h
      have ih := startsWith_length_le ps cs h.2
      simp only [List.length_cons]
      omega

theorem replaceAll_length_le (pat rep : List Char) (h : rep.length ≤ pat.length) :
    ∀ (fuel : Nat) (text : List Char),
      (replaceAll pat rep fuel text).length ≤ text.length
  | 0, _ => by simp [replaceAll]
  | Nat.succ _, [] => by simp [replaceAll]
  | Nat.succ n, c :: cs => by
      simp only [replaceAll]
      split
      · rename_i hmatch
        have ih := replaceAll_length_le pat rep h n ((c :: cs).drop pat.length)
        have hplen := startsWith_length_le pat (c :: cs) hmatch
        rw [List.length_drop] at ih
        simp only [List.length_append]
        omega
      · rename_i hnomatch
        have ih := replaceAll_length_le pat rep h n cs
        simp only [List.length_cons]
        omega

theorem unescape_length_le (text : List Char) : (unescape text).length ≤ text.length := by
  unfold unescape
  let s1 := replaceAll ['\\', 'r', '\\', 'n'] ['\n'] (text.length + 1) text
  let s2 := replaceAll ['\\', 'n'] ['\n'] (s1.length + 1) s1
  show (replaceAll ['\\', 'r'] ['\n'] (s2.length + 1) s2).length ≤ text.length
  have h1 : s1.length ≤ text.length :=
    replaceAll_length_le ['\\', 'r', '\\', 'n'] ['\n'] (by decide) (text.length + 1) text
  have h2 : s2.length ≤ s1.length :=
    replaceAll_length_le ['\\', 'n'] ['\n'] (by decide) (s1.length + 1) s1
  have h3 : (replaceAll ['\\', 'r'] ['\n'] (s2.length + 1) s2).length ≤ s2.length :=
    replaceAll_length_le ['\\', 'r'] ['\n'] (by decide) (s2.length + 1) s2
  omega

/-! ## Conformance: the shapes the Rust unit tests pin -/

/-- `"word[1] next"` → `"word next"`. -/
example : strip 1 ['w','o','r','d','[','1',']',' ','n','e','x','t']
    = ['w','o','r','d',' ','n','e','x','t'] := by decide

/-- `"word [1] next"` → `"word next"`: the space before the marker goes with it. -/
example : strip 1 ['w','o','r','d',' ','[','1',']',' ','n','e','x','t']
    = ['w','o','r','d',' ','n','e','x','t'] := by decide

/-- `"[1] Leads the sentence"` → `"Leads the sentence"`. -/
example : strip 1
    ['[','1',']',' ','L','e','a','d','s',' ','t','h','e',' ','s','e','n','t','e','n','c','e']
    = ['L','e','a','d','s',' ','t','h','e',' ','s','e','n','t','e','n','c','e'] := by decide

/-- A run collapses: `"channels [1][2][3][4]. Prices are per seat [2]."` with
four sources. -/
example : strip 4
    ('C' :: 'a' :: 'r' :: 'e' :: ' ' :: 'B' :: 'u' :: 's' :: ' ' :: 'r' :: 'u' :: 'n' :: 's'
     :: ' ' :: 'i' :: 'n' :: ' ' :: 'y' :: 'o' :: 'u' :: 'r' :: ' ' :: 'o' :: 'w' :: 'n'
     :: ' ' :: 'c' :: 'h' :: 'a' :: 'n' :: 'n' :: 'e' :: 'l' :: 's' :: ' ' :: '[' :: '1'
     :: ']' :: '[' :: '2' :: ']' :: '[' :: '3' :: ']' :: '[' :: '4' :: ']' :: '.' :: ' '
     :: 'P' :: 'r' :: 'i' :: 'c' :: 'e' :: 's' :: ' ' :: 'a' :: 'r' :: 'e' :: ' ' :: 'p'
     :: 'e' :: 'r' :: ' ' :: 's' :: 'e' :: 'a' :: 't' :: ' ' :: '[' :: '2' :: ']' :: '.'
     :: [])
    = ('C' :: 'a' :: 'r' :: 'e' :: ' ' :: 'B' :: 'u' :: 's' :: ' ' :: 'r' :: 'u' :: 'n' :: 's'
     :: ' ' :: 'i' :: 'n' :: ' ' :: 'y' :: 'o' :: 'u' :: 'r' :: ' ' :: 'o' :: 'w' :: 'n'
     :: ' ' :: 'c' :: 'h' :: 'a' :: 'n' :: 'n' :: 'e' :: 'l' :: 's' :: '.' :: ' ' :: 'P'
     :: 'r' :: 'i' :: 'c' :: 'e' :: 's' :: ' ' :: 'a' :: 'r' :: 'e' :: ' ' :: 'p' :: 'e'
     :: 'r' :: ' ' :: 's' :: 'e' :: 'a' :: 't' :: '.'
     :: []) := by decide

/-- A comma list (`[1, 2]`) is the other shape the models produce. -/
example : strip 2 ['a',' ','[','1',',',' ','2',']',' ','b'] = ['a',' ','b'] := by decide

/-- A bracket above a finite bound is the prose's own, not a citation: `[2026]` stays. -/
example : strip 4 ['T','h','e',' ','2','0','2','6',' ','[','5',']',' ','r','e','v','i','e','w']
    = ['T','h','e',' ','2','0','2','6',' ','[','5',']',' ','r','e','v','i','e','w'] := by decide

/-- Nested brackets, exactly the Rust test vector `"a [x] and [[2]] b [9]"`. -/
example : strip 3
    ['a',' ','[','x',']',' ','a','n','d',' ','[','[','2',']',']',' ','b',' ','[','9',']']
    = ['a',' ','[','x',']',' ','a','n','d',' ','[',']',' ','b',' ','[','9',']'] := by decide

/-- Adjacent brackets keep the outer `[` while the inner marker goes; a single
pass would join the pieces into a new `[2]`. The fixpoint removes it, and
`strip_idempotent` proves the result is stable for every input. -/
example : strip 2 ['[','[','1',']','2',']'] = [] := by decide

example : strip 2 (strip 2 ['[','[','1',']','2',']']) = strip 2 ['[','[','1',']','2',']'] := by
  decide

/-! ## The faq reply's grounding branch -/

/-- No citations: the fallback, whatever the answer says. -/
example (numbers : List (Option Nat)) (a : List Char) :
    composeFaq numbers [] (some a) = Reply.fallback := by simp [composeFaq]

/-- No answer: the fallback. -/
example (numbers : List (Option Nat)) (citations : List Nat) :
    composeFaq numbers citations none = Reply.fallback := by simp [composeFaq]

/-- A blank answer: the fallback even with citations. -/
example (numbers : List (Option Nat)) (citations : List Nat) (a : List Char)
    (h : trim a = []) :
    composeFaq numbers citations (some a) = Reply.fallback := by
  simp [composeFaq, h]

/-- A cited, non-blank answer is shown with its marker removed. -/
example :
    composeFaq [some 1] [7] (some ['H','i',' ','[','1',']']) = Reply.answer ['H','i'] := by
  decide

/-- The escape conversion turns the two characters `\n` into a real newline. -/
example : unescape ['a','\\','n','b'] = ['a','\n','b'] := by decide

/-- A newline-escaped faq answer keeps its real line break and loses the marker. -/
example :
    composeFaq [some 1] [1] (some ['a','\\','n','b',' ','[','1',']']) =
      Reply.answer ['a','\n','b'] := by decide

/-! ## Axiom audit

`POST /api/check` answers `valid: true` for exit 0 with no error, and a proof hole is only a
warning. The runner parses these lines and refuses `sorryAx` (and any axiom outside the three Lean
core admits). A theorem renamed here without updating `proof/run.mjs` fails the check. -/

#print axioms trimLeft_length_le
#print axioms trimRight_length_le
#print axioms trim_length_le
#print axioms dropTrailingSpace_length_le
#print axioms takeUntilClose_snd_length_le
#print axioms stripGo_length_le
#print axioms stripPass_length_le
#print axioms trimLeft_eq_or_shorter
#print axioms trimRight_eq_or_shorter
#print axioms trim_eq_or_shorter
#print axioms stripGo_eq_or_shorter
#print axioms stripPass_eq_or_shorter
#print axioms stripFix_stable
#print axioms stripFix_of_stable
#print axioms strip_idempotent
#print axioms startsWith_length_le
#print axioms replaceAll_length_le
#print axioms unescape_length_le

end CareBus
