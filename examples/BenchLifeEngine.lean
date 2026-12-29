import Mtg.Life

open Mtg

@[noinline] def step (state : LifeState) (index : Nat) : LifeState :=
  match index % 4 with
  | 0 => applyLifeEffect state .p1 (.gainLife 1)
  | 1 => applyLifeEffect state .p2 (.gainLife 1)
  | 2 => applyLifeEffect state .p1 (.loseLife 1)
  | _ => applyLifeEffect state .p2 (.loseLife 1)

def main (args : List String) : IO Unit := do
  let some count := args.head?.bind String.toNat?
    | throw (IO.userError "expected iteration count")
  let mut state : LifeState := ⟨20, 20⟩
  let before ← IO.monoNanosNow
  for index in [:count] do
    state := step state index
  let after ← IO.monoNanosNow
  IO.println s!"{state.playerOneLife} {state.playerTwoLife} {after - before}"
