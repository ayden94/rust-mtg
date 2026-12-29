pub mod combo_runner;
mod face_transition;
mod identity;
mod life;
pub mod loop_certificate;
pub mod numbers;
pub mod payments;
pub mod progression;
pub mod replay_lift;
pub mod turn;
pub mod zone_kernel;

use vstd::prelude::*;

verus! {
    #[verifier::external]
    mod protocol;

    #[verifier::external]
    fn main() -> std::io::Result<std::process::ExitCode> {
        protocol::run()
    }
}
