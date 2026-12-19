use sin_engine::Progress;

use super::command::Cmd;
use super::message::Msg;

/// How far work has got, and whether the user has asked it to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnderWay {
    /// How far the work has got.
    pub progress: Option<Progress>,
    /// Whether the user has asked it to stop.
    pub cancelling: bool,
}

impl UnderWay {
    /// Work just started: nothing done yet and no stop asked for.
    pub const STARTED: Self = Self { progress: None, cancelling: false };

    /// Takes progress and the user's asking to stop, and asks the work to
    /// stop the first time; any other message is given back.
    pub(super) fn take(&mut self, msg: Msg) -> Result<Vec<Cmd>, Msg> {
        match msg {
            Msg::Progress(progress) => {
                self.progress = Some(progress);
                Ok(vec![])
            }
            Msg::CancelRequested => {
                let first = !self.cancelling;
                self.cancelling = true;
                Ok(if first { vec![Cmd::Cancel] } else { vec![] })
            }
            msg => Err(msg),
        }
    }
}
