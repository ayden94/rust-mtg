use super::*;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Exact {
        rounds: u64,
        body: Vec<Node>,
        #[serde(default)]
        responses: Vec<Response>,
        intervention: Option<Command>,
        answers: Option<Vec<usize>>,
    },
    Mandatory {
        #[serde(default)]
        declined: Vec<Seat>,
        intervention: Option<Command>,
        #[serde(default)]
        window: usize,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Node {
    Repeat(Repeat),
    Command(Box<Command>),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub(super) times: u64,
    pub(super) body: Vec<Node>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Response {
    Accept {
        actor: Seat,
    },
    Shorten {
        actor: Seat,
        round: u64,
        index: usize,
        choice: Option<usize>,
    },
}
