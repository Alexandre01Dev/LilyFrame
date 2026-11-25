//! The network: fetch, XMLHttpRequest and WebSocket to other origins than the page's site, over the system's HTTP stack,
//! for the hosts that grant the `net` capability (caps.rs). In progress on lily/net: the transport comes next.

use crate::caps::refusal;
use crate::world::World;

pub fn op(world: &World, op: &str, _arg: &str) -> Result<String, String> {
    if !world.caps().granted("net") {
        return Err(refusal("net", op));
    }
    Err(format!("NotSupportedError: {op}: the bridge's network transport is not built yet"))
}
