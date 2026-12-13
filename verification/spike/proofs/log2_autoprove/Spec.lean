-- SPDX-License-Identifier: MIT
/-
Baseline-only specification: no functional property. Anneal's always-on
Profile v1 safety obligation (no UB, no fault, under -Coverflow-checks=no)
is the only claim. Expect an anti-vacuity [WARN] for the trivial property.
-/
module
prelude
public import Trusted.MirSemantics

@[expose] public section

namespace Spec

open Trusted.MirSemantics

def specs : Specs :=
  { safety := fun _ _ => True
    property := fun _ => True }

end Spec

end
