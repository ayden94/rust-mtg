pub mod combo_runner;
mod face_transition;
mod identity;
pub mod judge;
pub mod judge_actions;
pub mod judge_active23;
pub mod judge_attachments;
pub mod judge_battle23;
pub mod judge_cast23;
pub mod judge_casting;
pub mod judge_changes;
pub mod judge_choices22;
pub mod judge_combat;
pub mod judge_combat24;
pub mod judge_construction;
pub mod judge_cost19;
pub mod judge_counter23;
pub mod judge_defenders;
pub mod judge_definitions;
pub mod judge_effects;
pub mod judge_effects20;
pub mod judge_entry;
pub mod judge_exceptions22;
pub mod judge_exchange22;
pub mod judge_faces;
pub mod judge_faces22;
pub mod judge_formats;
pub mod judge_formats26;
pub mod judge_formulas20;
pub mod judge_growth;
pub mod judge_hidden22;
pub mod judge_identity22;
pub mod judge_keywords;
pub mod judge_layers;
pub mod judge_lib22;
pub mod judge_link21;
pub mod judge_links23;
pub mod judge_loop;
pub mod judge_loop25;
pub mod judge_mechanics;
pub mod judge_mode19;
pub mod judge_modes;
pub mod judge_objects21;
pub mod judge_origin23;
pub mod judge_price23;
pub mod judge_random;
pub mod judge_range;
pub mod judge_resource22;
pub mod judge_retarget19;
pub mod judge_seats26;
pub mod judge_settle;
pub mod judge_setup;
pub mod judge_shields;
pub mod judge_stage22;
pub mod judge_status22;
pub mod judge_team;
pub mod judge_teams26;
pub mod judge_tokens22;
pub mod judge_traits23;
pub mod judge_trigger20;
pub mod judge_triggers;
pub mod judge_turns;
pub mod judge_turnup21;
pub mod judge_variant22;
pub mod judge_variants;
pub mod judge_view;
pub mod judge_zones;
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
