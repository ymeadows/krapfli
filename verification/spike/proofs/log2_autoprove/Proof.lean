-- SPDX-License-Identifier: MIT
module
prelude
public import Expected
import Anneal.AiPcc.MirPcc

namespace Proof

open Trusted.MirSemantics Anneal.MirWp Anneal.AiPcc

private theorem body0_verified :
    BodyVerified Captured.program 0 Captured.body_0
      (Spec.specs.safety Captured.body_0.identity) :=
  AutoProve.bodyVerified_of_autoVerifyAcyclic rfl rfl rfl

public theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, True.intro⟩
  have hAll : BodiesVerified Captured.program Spec.specs 0 Captured.program.bodies :=
    ⟨body0_verified, True.intro⟩
  intro defId body found
  have hSub := bodiesVerified_getElem hAll defId body found
  rw [Nat.zero_add] at hSub
  exact hSub

end Proof
