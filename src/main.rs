mod identity;
mod life;

use vstd::prelude::*;

verus! {
    #[verifier::external]
    mod protocol;

    #[verifier::external]
    fn main() -> std::io::Result<std::process::ExitCode> {
        protocol::run()
    }
}
