//! The scripts' side of the tests that change a page in place without the JS bridge: a world whose mutation records are
//! the ones a test gives, and the JS id of an element. Included by `#[path]`, as `support/lfh.rs` is.

use lilyframe_host::json::Json;

/// A world that answers as the JS bridge would: its mutation records are the ones given, one batch per call.
pub struct FakeWorld {
    pub batches: Vec<String>,
}

impl lilyframe_host::scripts::JsWorld for FakeWorld {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(if name == "__lily_mutations" { self.batches.pop().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The JS id of the element with this id attribute in the DOM the scripts were given.
pub fn js_id(tree: &Json, id: &str) -> i32 {
    fn walk(n: &Json, id: &str) -> Option<i32> {
        if n.get("a").and_then(|a| a.get("id")).and_then(Json::str) == Some(id) {
            return n.get("i").and_then(Json::int).map(|v| v as i32);
        }
        n.get("c").map(Json::array).unwrap_or(&[]).iter().find_map(|c| walk(c, id))
    }
    walk(tree, id).unwrap_or_else(|| panic!("#{id}"))
}
