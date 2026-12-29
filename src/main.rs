mod identity;
mod life;
pub mod progression;

use vstd::prelude::*;

verus! {
    #[verifier::external]
    mod protocol;

    #[verifier::external]
    fn main() -> std::io::Result<std::process::ExitCode> {
        protocol::run()
    }
}
