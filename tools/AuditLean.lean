import Lean
import Mtg

open Lean

-- Run with the Lean M6 project as the working directory. Look up the
-- compiled declarations, including private lemmas, not their source text.
run_elab do
  let env ← getEnv
  let mut rows : Array String := #[]
  let mut privateCount : Nat := 0
  for (name, info) in env.constants do
    let some idx := env.getModuleIdxFor? name | continue
    let moduleName := env.header.moduleNames[idx.toNat]!
    unless (`Mtg).isPrefixOf moduleName do continue
    if let .axiomInfo _ := info then
      throwError "Unexpected project axiom: {name}"
    let displayName := privateToUserName name
    unless info.isTheorem && !displayName.isInternal && !env.isProjectionFn name do continue
    let some ranges ← findDeclarationRanges? name | continue
    let axioms ← collectAxioms name
    for dependency in axioms do
      unless #[`propext, `Classical.choice, `Quot.sound].contains dependency do
        throwError "{displayName} depends on {dependency}"
    let visibility := if name == displayName then "public" else "private"
    if name != displayName then privateCount := privateCount + 1
    let line := ranges.selectionRange.pos.line
    let deps := String.intercalate "," (axioms.toList.map toString)
    rows := rows.push s!"{moduleName}:{line}\t{visibility}\t{displayName}\t{deps}"
  if rows.size != 81 || privateCount != 9 then
    throwError "Unexpected M6 theorem inventory: {rows.size} total, {privateCount} private"
  for row in rows.qsort (· < ·) do
    IO.println row
