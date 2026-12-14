//! Pure, platform-independent logic ported from the C# band; no Win32 calls live here.
// Nothing wires these in yet; later tasks do.
#![allow(dead_code)]

pub mod color;
pub mod input;
pub mod layout;
pub mod session;
pub mod timeline;
pub mod version;
