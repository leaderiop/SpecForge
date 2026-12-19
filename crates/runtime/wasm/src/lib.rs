//! The host side of the extension protocol: the `WasmRuntime` port every extension call goes through, the typed
//! calls (`ExtensionCalls`) whose every failure is one E028 (ADR 0013), the sandbox limits the host holds an
//! extension to (ADR 0037), and, under `testing`, the in-process runtime. Its production adapter is
//! `specforge-component`.

pub mod answers;
pub mod calls;
mod host_calls;
pub mod ports;
pub mod protocol;
pub mod reported;
pub mod runtime;
pub mod sandbox;
#[cfg(feature = "testing")]
pub mod testing;

pub use answers::{Hooked, Prompted, Said};
pub use calls::{CallError, CallFailure, Encoded, ExtensionCalls, Handshake, pass_diagnostics};
pub use ports::{PortCall, PortSession};
pub use reported::{Checked, CheckedItem, Finding, Noted, Passed, Ruled, Summary};
pub use runtime::{ExtensionSettings, LoadError, WasmCallResult, WasmRuntime, WasmTrapInfo};
pub use sandbox::{Limits, Sandbox};
pub use specforge_effects::Provenance;
