//! Header common to v1 output envelopes. Unknown output flags do not affect admission.

pub(super) const MAGIC: u32 = 0x5343_5253;
pub(super) const VERSION: u32 = 0x0001_0000;

pub(super) fn accepts(magic: u32, version: u32, defined: u32, minimum: u32, extent: u32) -> bool {
    magic == MAGIC && version >> 16 == VERSION >> 16 && (minimum..=extent).contains(&defined)
}
