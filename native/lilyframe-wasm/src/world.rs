//! The page's scripts, run by somebody else: calls go out, the DOM's changes come in.

use lilyframe_host::record::Record;
use lilyframe_host::scripts::JsWorld;

pub trait Outside {
    /// One of the host's calls (`__lily_load`, `__lily_event`…): its answer.
    fn call(&mut self, name: &str, arg: &str) -> String;
    /// Whether there are changes to take.
    fn changed(&self) -> bool;
    fn changes(&mut self) -> Vec<Record>;
}

pub struct World<O>(pub O);

impl<O: Outside> JsWorld for World<O> {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        Ok(self.0.call(name, arg))
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }

    fn runs_host_scripts(&self) -> bool {
        false
    }

    fn can_defer_resize_layout(&self) -> bool {
        true
    }

    fn pending(&self) -> bool {
        self.0.changed()
    }

    fn take_records(&mut self) -> Option<Vec<Record>> {
        Some(self.0.changes())
    }
}
